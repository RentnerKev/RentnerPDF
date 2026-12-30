//! Display-list snapshots of the corpus documents in `fixtures/documents`:
//! every page's rectangles and glyph runs as readable text in
//! `tests/snapshots/<document>.txt`, so layout changes show up as line diffs
//! in reviews. The display list is internal (the boundary between layout and
//! the PDF writer), hence a colocated test. Fonts are the bundled Noto Sans
//! family registered as default fonts, like `createEngine()`.
//!
//! `RENTNERPDF_UPDATE_SNAPSHOTS=1` (`bun run test:snapshots:update`) rewrites
//! changed snapshots and removes stale ones instead of failing.
//!
//! Documents with more than [`FULL_PAGES`] pages (the 10,000-row data
//! table) keep the first two, the middle and the last two pages and a hash
//! of the whole dump, so every page is still checked.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::display::{
    Affine, DisplayItem, DisplayList, Fill, FillRule, Gradient, GradientKind, LinkTarget, Segment,
    VectorPath,
};
use crate::engine::FontSet;
use crate::layout::layout;
use crate::limits::Limits;
use crate::parallel::Parallel;
#[cfg(not(target_arch = "wasm32"))]
use crate::parallel::WorkPool;
use crate::style::{StyleSystem, ThemeOptions, ThemeStylesheet, style_document};
use crate::test_support::font_registry;
use crate::text::FontRegistry;

const UPDATE_VARIABLE: &str = "RENTNERPDF_UPDATE_SNAPSHOTS";
/// Unchanged lines shown around each change in a failure message.
const CONTEXT: usize = 2;

/// Documents with more pages are abridged to selected pages and a hash.
const FULL_PAGES: usize = 24;

#[cfg(not(target_arch = "wasm32"))]
static POOL: LazyLock<WorkPool> = LazyLock::new(|| WorkPool::new(4));

/// The corpus fonts (`fixtures/fonts/corpus.json`) as user fonts: the four
/// bundled Noto Sans faces, then the fonts of the S6 typography documents.
static FAMILY: LazyLock<FontSet> = LazyLock::new(|| {
    let root = manifest().join("..");
    let file: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("fixtures/fonts/corpus.json")).expect("corpus fonts"),
    )
    .expect("corpus fonts JSON");
    let paths = file["fonts"].as_array().into_iter().flatten();
    let fonts = font_registry(paths.map(|path| path.as_str().expect("font path")));
    FontSet::new(0, 0, fonts)
});

/// The corpus theme (`fixtures/themes/corpus.json`), as every corpus engine
/// reads it; it only adds tokens.
static STYLES: LazyLock<StyleSystem> = LazyLock::new(|| {
    let fixtures = manifest().join("../fixtures");
    let file: serde_json::Value = serde_json::from_slice(
        &std::fs::read(fixtures.join("themes/corpus.json")).expect("corpus theme"),
    )
    .expect("corpus theme JSON");
    let mut theme = ThemeOptions::default();
    for stylesheet in file["stylesheets"].as_array().into_iter().flatten() {
        let path = stylesheet["path"].as_str().expect("stylesheet path");
        let css = std::fs::read_to_string(fixtures.join(path)).expect("stylesheet");
        let mut themed = ThemeStylesheet::new(css).with_source(path);
        if let Some(scopes) = stylesheet["scopes"].as_array() {
            themed = themed.with_scopes(scopes.iter().filter_map(|scope| scope.as_str()));
        }
        theme.stylesheets.push(themed);
    }
    for (name, value) in file["variables"].as_object().into_iter().flatten() {
        let value = value.as_str().expect("string value").to_owned();
        theme.variables.push((name.clone(), value));
    }
    let (styles, warnings) = StyleSystem::from_options(&theme);
    assert!(warnings.is_empty(), "corpus theme: {warnings:?}");
    styles
});

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The bounding box of a path's points and control points, and its
/// number of segments.
fn outline(path: &VectorPath) -> String {
    let mut points = Vec::new();
    for segment in &path.segments {
        match *segment {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) => points.push((x, y)),
            Segment::QuadTo(x1, y1, x, y) => points.extend([(x1, y1), (x, y)]),
            Segment::CubicTo(x1, y1, x2, y2, x, y) => points.extend([(x1, y1), (x2, y2), (x, y)]),
            Segment::Close => {}
        }
    }
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (x, y) in points {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    if left > right {
        return format!("empty {}seg", path.segments.len());
    }
    format!(
        "{left:.2} {top:.2} {:.2}x{:.2} {}seg",
        right - left,
        bottom - top,
        path.segments.len()
    )
}

fn color(fill: Fill) -> String {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut text = format!(
        "#{:02x}{:02x}{:02x}",
        channel(fill.r),
        channel(fill.g),
        channel(fill.b)
    );
    if fill.opacity < 1.0 {
        let _ = write!(text, "/{:.0}%", fill.opacity * 100.0);
    }
    text
}

fn gradient(gradient: &Gradient) -> String {
    let kind = match gradient.kind {
        GradientKind::Linear { .. } => "linear",
        GradientKind::Radial { .. } => "radial",
        GradientKind::Conic => "conic",
    };
    let matrix = gradient.transform.0.map(|value| format!("{value:.2}"));
    let stops: Vec<String> = gradient
        .stops
        .iter()
        .map(|stop| {
            let [r, g, b] = stop.color;
            let fill = Fill {
                r,
                g,
                b,
                opacity: stop.opacity,
            };
            format!("{} {:.3}", color(fill), stop.offset)
        })
        .collect();
    format!("{kind} [{}] {}", matrix.join(" "), stops.join(", "))
}

/// One line per display item, link area, anchor and outline entry; lengths
/// in points with two decimals.
fn dump(name: &str, list: &DisplayList, fonts: &FontRegistry) -> String {
    let faces: Vec<_> = fonts.infos().collect();
    let mut out = format!(
        "{name}: {} page{}\n",
        list.pages.len(),
        if list.pages.len() == 1 { "" } else { "s" }
    );
    for (index, page) in list.pages.iter().enumerate() {
        let _ = writeln!(
            out,
            "\npage {}: {:.2} x {:.2}",
            index + 1,
            page.width,
            page.height
        );
        for item in &page.items {
            match item {
                DisplayItem::Rect(rect) => {
                    let _ = writeln!(
                        out,
                        "  rect {:.2} {:.2} {:.2}x{:.2} {}",
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        color(rect.fill)
                    );
                }
                DisplayItem::Tiles(tiles) => {
                    let (image, area) = (&tiles.image, &tiles.area);
                    let _ = writeln!(
                        out,
                        "  tiles {:.2} {:.2} {:.2}x{:.2} every {:.2} {:.2} in {:.2} {:.2} {:.2}x{:.2} asset {}",
                        image.x,
                        image.y,
                        image.width,
                        image.height,
                        tiles.step[0],
                        tiles.step[1],
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                        image.asset
                    );
                }
                DisplayItem::Glyphs(run) => {
                    let run = page.glyphs.get(run);
                    let mut face = faces.get(run.font.id.index()).map_or_else(
                        || format!("font {}", run.font.id.index()),
                        |face| {
                            format!("{} {} {:?}", face.family(), face.weight(), face.style())
                                .to_lowercase()
                        },
                    );
                    // A variable font instance: its axis positions.
                    for value in run.font.variation.values() {
                        let tag = String::from_utf8_lossy(&value.tag);
                        let _ = write!(face, " {tag}={}", value.value);
                    }
                    let width: f32 = run.glyphs.iter().map(|glyph| glyph.advance).sum();
                    let _ = writeln!(
                        out,
                        "  text {:.2} {:.2} w={:.2} {face} {:.2}pt {} {:?}",
                        run.x,
                        run.baseline,
                        width * run.size,
                        run.size,
                        color(run.fill),
                        run.text
                    );
                }
                DisplayItem::Image(image) => {
                    let _ = write!(
                        out,
                        "  image {:.2} {:.2} {:.2}x{:.2} asset={}",
                        image.x, image.y, image.width, image.height, image.asset
                    );
                    if let Some(clip) = &image.clip {
                        let _ = write!(
                            out,
                            " clip {:.2} {:.2} {:.2}x{:.2}",
                            clip.x, clip.y, clip.width, clip.height
                        );
                    }
                    out.push('\n');
                }
                DisplayItem::Path(item) => {
                    let rule = match item.rule {
                        FillRule::NonZero => "nonzero",
                        FillRule::EvenOdd => "evenodd",
                    };
                    let _ = writeln!(
                        out,
                        "  path {} {rule} {}",
                        outline(&item.path),
                        color(item.fill)
                    );
                }
                DisplayItem::Gradient(item) => {
                    let _ = writeln!(
                        out,
                        "  gradient {} {}",
                        outline(&item.path),
                        gradient(&item.gradient)
                    );
                }
                DisplayItem::Shadow(item) => {
                    let shape = &item.shape;
                    let [left, top, right, bottom] = item.bounds;
                    let _ = writeln!(
                        out,
                        "  {}shadow {} of {:.2}×{:.2} at {:.2},{:.2} blur {:.2} in {left:.2},{top:.2} {right:.2},{bottom:.2}",
                        if item.inset { "inset " } else { "" },
                        color(item.fill),
                        shape.width,
                        shape.height,
                        item.x,
                        item.y,
                        shape.deviation * 2.0,
                    );
                }
                DisplayItem::Stroke(item) => {
                    let _ = write!(
                        out,
                        "  stroke {} w={:.2} {:?} {}",
                        outline(&item.path),
                        item.width,
                        item.cap,
                        color(item.fill)
                    );
                    if let Some((array, offset)) = &item.dash {
                        let array: Vec<String> =
                            array.iter().map(|length| format!("{length:.2}")).collect();
                        let _ = write!(out, " dash [{}] {offset:.3}", array.join(" "));
                    }
                    out.push('\n');
                }
                DisplayItem::PushClip(path) => {
                    let _ = writeln!(out, "  clip {}", outline(path));
                }
                DisplayItem::PopClip => out.push_str("  end clip\n"),
                DisplayItem::PushOpacity(opacity) => {
                    let _ = writeln!(out, "  opacity {opacity:.3}");
                }
                DisplayItem::PopOpacity => out.push_str("  end opacity\n"),
                DisplayItem::PushTransform(Affine([a, b, c, d, e, f])) => {
                    let _ = writeln!(out, "  transform {a:.4} {b:.4} {c:.4} {d:.4} {e:.2} {f:.2}");
                }
                DisplayItem::PopTransform => out.push_str("  end transform\n"),
                DisplayItem::PdfPage(embedded) => {
                    let _ = writeln!(
                        out,
                        "  pdf-page {:.2} {:.2} {:.2}x{:.2} asset={} page={}",
                        embedded.x,
                        embedded.y,
                        embedded.width,
                        embedded.height,
                        embedded.asset,
                        embedded.page
                    );
                }
            }
        }
        for link in &page.links {
            let target = match &link.target {
                LinkTarget::Uri(uri) => uri.to_string(),
                LinkTarget::Anchor(name) => format!("#{name}"),
            };
            let _ = writeln!(
                out,
                "  link {:.2} {:.2} {:.2}x{:.2} -> {target}",
                link.x, link.y, link.width, link.height
            );
        }
    }
    if !list.anchors.is_empty() {
        out.push_str(
            "
anchors
",
        );
    }
    for anchor in &list.anchors {
        let position = anchor.position;
        let _ = writeln!(
            out,
            "  #{} page {} {:.2} {:.2}",
            anchor.name,
            position.page + 1,
            position.x,
            position.y
        );
    }
    if !list.outline.is_empty() {
        out.push_str(
            "
outline
",
        );
    }
    for entry in &list.outline {
        let position = entry.position;
        let indent = "  ".repeat(usize::from(entry.level));
        let _ = writeln!(
            out,
            "{indent}{:?} page {} {:.2} {:.2}",
            entry.title,
            position.page + 1,
            position.x,
            position.y
        );
    }
    out
}

/// A corpus document: name, IR JSON and the assets from `<name>.assets.json`.
struct Document {
    name: String,
    json: Vec<u8>,
    assets: Vec<Vec<u8>>,
}

fn snapshot(document: &Document) -> String {
    let limits = Limits::default();
    let ir = crate::decode::decode(&document.json, &document.assets, &limits)
        .expect("valid corpus document");
    let assets =
        super::load_assets(&ir, document.assets.clone(), &FAMILY, &limits).expect("assets");
    let (styles, _) = style_document(&ir, &STYLES, false).expect("styles");
    // Texts are shaped on four threads, so the snapshots also cover
    // parallel shaping.
    #[cfg(not(target_arch = "wasm32"))]
    let parallel = Parallel::new(Some(&POOL));
    #[cfg(target_arch = "wasm32")]
    let parallel = Parallel::default();
    let text = super::text_context(FAMILY.registry(), &limits);
    let output = layout(&ir, styles, text, parallel, &assets).expect("layout");
    abridge(dump(&document.name, &output.display, FAMILY.registry()))
}

/// The pages a long document's snapshot keeps (from 0).
fn selected_pages(count: usize) -> Vec<usize> {
    if count <= FULL_PAGES {
        return (0..count).collect();
    }
    let mut pages = vec![0, 1, count / 2, count - 2, count - 1];
    pages.dedup();
    pages
}

/// Keeps the selected pages of a dump with more than [`FULL_PAGES`] pages
/// and adds the FNV-1a hash of the whole dump.
fn abridge(full: String) -> String {
    let starts: Vec<usize> = full
        .match_indices("\npage ")
        .map(|(index, _)| index)
        .collect();
    if starts.len() <= FULL_PAGES {
        return full;
    }
    // The page sections end where the next one, or the anchors and the
    // outline after the last page, begin.
    let tail = ["\nanchors\n", "\noutline\n"]
        .iter()
        .filter_map(|marker| full.find(marker))
        .min()
        .unwrap_or(full.len());
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in full.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = full[..starts[0]].to_owned();
    let _ = writeln!(
        out,
        "full dump: {} bytes, FNV-1a {hash:016x}; showing pages {}",
        full.len(),
        selected_pages(starts.len())
            .iter()
            .map(|page| (page + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    for page in selected_pages(starts.len()) {
        let end = starts.get(page + 1).copied().unwrap_or(tail);
        out.push_str(&full[starts[page]..end]);
    }
    out.push_str(&full[tail..]);
    out
}

/// A line diff (longest common subsequence) with [`CONTEXT`] lines around changes.
fn diff(expected: &str, actual: &str) -> String {
    let old: Vec<&str> = expected.lines().collect();
    let new: Vec<&str> = actual.lines().collect();
    // lengths[i][j]: common subsequence length of old[i..] and new[j..].
    let mut lengths = vec![vec![0_u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            lengths[i][j] = if old[i] == new[j] {
                lengths[i + 1][j + 1] + 1
            } else {
                lengths[i + 1][j].max(lengths[i][j + 1])
            };
        }
    }
    let mut lines: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            lines.push((' ', old[i]));
            i += 1;
            j += 1;
        } else if i < old.len() && (j == new.len() || lengths[i + 1][j] >= lengths[i][j + 1]) {
            lines.push(('-', old[i]));
            i += 1;
        } else {
            lines.push(('+', new[j]));
            j += 1;
        }
    }
    let changed: Vec<usize> = (0..lines.len()).filter(|&k| lines[k].0 != ' ').collect();
    let mut out = String::new();
    let mut last_shown = None;
    for (k, (sign, line)) in lines.iter().enumerate() {
        let near = changed.iter().any(|&change| change.abs_diff(k) <= CONTEXT);
        if !near {
            continue;
        }
        if last_shown.is_some_and(|last: usize| last + 1 < k) || (last_shown.is_none() && k > 0) {
            out.push_str("  ...\n");
        }
        let _ = writeln!(out, "{sign} {line}");
        last_shown = Some(k);
    }
    out
}

fn corpus() -> Vec<Document> {
    let fixtures = manifest().join("../fixtures");
    let directory = fixtures.join("documents");
    let mut documents: Vec<Document> = std::fs::read_dir(&directory)
        .expect("fixtures/documents")
        .map(|entry| entry.expect("directory entry").path())
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?;
            let name = file.strip_suffix(".json")?;
            (!name.ends_with(".assets")).then(|| name.to_owned())
        })
        .map(|name| {
            let json =
                std::fs::read(directory.join(format!("{name}.json"))).expect("corpus document");
            // Asset paths are relative to `fixtures/`.
            let assets = std::fs::read(directory.join(format!("{name}.assets.json")))
                .map(|list| {
                    let paths: Vec<String> = serde_json::from_slice(&list).expect("asset list");
                    paths
                        .iter()
                        .map(|path| std::fs::read(fixtures.join(path)).expect("asset"))
                        .collect()
                })
                .unwrap_or_default();
            Document { name, json, assets }
        })
        .collect();
    documents.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(!documents.is_empty(), "no corpus documents");
    documents
}

fn stale_snapshots(directory: &Path, names: &[&str]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut stale: Vec<PathBuf> = entries
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_none_or(|stem| !names.contains(&stem))
        })
        .collect();
    stale.sort();
    stale
}

#[test]
fn display_lists_match_the_snapshots() {
    let update = std::env::var_os(UPDATE_VARIABLE).is_some_and(|value| value == "1");
    let directory = manifest().join("tests/snapshots");
    let documents = corpus();
    let mut failures = Vec::new();
    for document in &documents {
        let name = &document.name;
        let actual = snapshot(document);
        let path = directory.join(format!("{name}.txt"));
        let expected = std::fs::read_to_string(&path).ok();
        if expected.as_deref() == Some(actual.as_str()) {
            continue;
        }
        if update {
            std::fs::create_dir_all(&directory).expect("create tests/snapshots");
            std::fs::write(&path, &actual).expect("write snapshot");
            continue;
        }
        failures.push(match expected {
            Some(expected) => format!("{name}.txt\n{}", diff(&expected, &actual)),
            None => format!("{name}.txt is missing"),
        });
    }
    let names: Vec<&str> = documents
        .iter()
        .map(|document| document.name.as_str())
        .collect();
    for stale in stale_snapshots(&directory, &names) {
        if update {
            std::fs::remove_file(&stale).expect("remove stale snapshot");
        } else {
            failures.push(format!("stale snapshot {}", stale.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "display-list snapshots differ (- snapshot, + actual):\n\n{}\nIf the change is intended, \
         run `bun run test:snapshots:update` (or set {UPDATE_VARIABLE}=1) and commit the snapshots.",
        failures.join("\n")
    );
}

#[test]
fn frames_only_add_to_the_pages() {
    let mut compared = 0;
    for mut document in corpus() {
        // A standard does not allow frames.
        let ir: serde_json::Value = serde_json::from_slice(&document.json).expect("JSON");
        if ir.get("standards").is_some() {
            continue;
        }
        let plain = snapshot(&document);
        // An abridged snapshot ends with a hash of all pages.
        if plain.contains("FNV-1a") {
            continue;
        }
        document.json.splice(..1, *b"{\"debugLayout\":true,");
        let framed = snapshot(&document);
        let mut lines = framed.lines();
        for line in plain.lines() {
            assert!(
                lines.any(|other| other == line),
                "{}: {line} is missing or out of order",
                document.name
            );
        }
        assert!(framed.len() > plain.len(), "{}", document.name);
        compared += 1;
    }
    assert!(compared > 20, "{compared}");
}

#[test]
fn the_snapshot_diff_shows_changed_lines_with_context() {
    let expected = "a\nb\nc\nd\ne\nf\ng\n";
    let actual = "a\nb\nc\nD\ne\nf\ng\nh\n";
    assert_eq!(
        diff(expected, actual),
        "  ...\n  b\n  c\n- d\n+ D\n  e\n  f\n  g\n+ h\n"
    );
}
