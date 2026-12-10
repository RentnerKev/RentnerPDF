//! PDF structure snapshots: the corpus documents in `fixtures/documents` and
//! documents for what the corpus does not use (PDF/A levels, Factur-X,
//! PDF/UA-1, form fields and the letterhead redraw) are rendered and
//! described with [`common::structure`] in `tests/pdf-structure/<name>.txt`,
//! independently of the engine's PDF reader and writer. `fingerprints.txt`
//! holds the size and SHA-256 hash of every rendered file, as `sha256sum`
//! prints it. Moving code keeps the fingerprints; a writer that changes the
//! bytes but not the document keeps the descriptions. The fingerprints also
//! change with the engine version, which every file names as its producer.
//!
//! `RENTNERPDF_UPDATE_PDF_STRUCTURE=1` (`bun run test:pdf-structure:update`)
//! rewrites changed files and removes stale ones instead of failing. The
//! letterhead redraw needs the `letterhead-redraw` feature, as in
//! `bun run rust:test`; without it, its files stay as they are.

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use common::digest::sha256_hex;
use common::pdf::{flate_stream, pdf_of, stream};
use common::structure::describe;
use common::{corpus_documents, documents_engine, engine, fixture};
use rentnerpdf::RenderInput;

const UPDATE_VARIABLE: &str = "RENTNERPDF_UPDATE_PDF_STRUCTURE";
const FINGERPRINTS: &str = "fingerprints.txt";
/// Rendered only with the `letterhead-redraw` feature.
const LETTERHEAD_REDRAW: &str = "letterhead-redraw";
/// Unchanged lines shown around each change in a failure message.
const CONTEXT: usize = 2;

const META: &str =
    r#""meta":{"title":"Invoice","lang":"en","creationDate":"2026-12-01T09:30:00+01:00"}"#;
const PAGE: &str = r#"{"className":"p-[20mm]","children":[{"t":"text","role":"h1","text":"Invoice 2026-0042"},{"t":"text","text":"Payable within 14 days."}]}"#;
const ATTACHMENT: &str = r#""attachments":[{"asset":0,"name":"factur-x.xml","mimeType":"text/xml","description":"Factur-X invoice","relationship":"Alternative"}]"#;

struct Document {
    name: String,
    pdf: Vec<u8>,
}

/// The documents for features the corpus does not use: name, IR JSON and
/// asset buffers.
fn feature_documents() -> Vec<(&'static str, String, Vec<Vec<u8>>)> {
    let invoice = || fixture("zugferd/factur-x.xml");
    let mut documents = vec![
        (
            "pdf-a-1b",
            format!(r#"{{"v":1,{META},"standards":["pdf-a-1b"],"pages":[{PAGE}]}}"#),
            Vec::new(),
        ),
        (
            "pdf-a-2b-content",
            format!(
                r#"{{"v":1,{META},"standards":["pdf-a-2b"],"pages":[{{"children":[
                    {{"t":"text","role":"h1","text":"Report"}},
                    {{"t":"image","asset":0}},
                    {{"t":"image","asset":1,"className":"opacity-50"}},
                    {{"t":"svg","asset":2}},
                    {{"t":"view","href":"https://example.com","children":[{{"t":"text","text":"Link"}}]}}]}}]}}"#
            ),
            vec![
                fixture("images/photo.jpg"),
                fixture("images/rgba.png"),
                fixture("images/chart.svg"),
            ],
        ),
        (
            "pdf-a-3b-factur-x",
            format!(
                r#"{{"v":1,{META},"standards":["pdf-a-3b"],{ATTACHMENT},"facturX":{{"conformanceLevel":"EN 16931"}},"pages":[{PAGE}]}}"#
            ),
            vec![invoice()],
        ),
        (
            "pdf-a-4f-attachment",
            format!(r#"{{"v":1,{META},"standards":["pdf-a-4f"],{ATTACHMENT},"pages":[{PAGE}]}}"#),
            vec![invoice()],
        ),
        (
            "pdf-ua-1",
            r#"{"v":1,"meta":{"title":"Report","lang":"en"},"standards":["pdf-ua-1"],"pages":[{"className":"p-[20mm]","children":[
                {"t":"text","role":"h1","text":"Report"},
                {"t":"text","text":["Read the ",{"t":"span","text":"Bericht","lang":"de"}," first."]},
                {"t":"image","asset":0,"alt":"Portrait","className":"w-20"},
                {"t":"view","href":"https://example.com","children":[{"t":"text","text":"Example link"}]}]}]}"#
                .to_owned(),
            vec![fixture("images/photo.jpg")],
        ),
        (
            "form-fields",
            r#"{"v":1,"pages":[{"size":{"width":200,"height":200}},{"size":{"width":200,"height":200}}],"formFields":[
                {"type":"checkbox","name":"later","label":"Later","page":2,"rect":{"x":10,"y":12,"width":80,"height":18}},
                {"type":"text","name":"person","label":"Your name","page":1,"rect":{"x":10,"y":12,"width":80,"height":18},"value":"Ada"},
                {"type":"checkbox","name":"agree","label":"I agree","page":1,"rect":{"x":10,"y":40,"width":16,"height":16},"checked":true}]}"#
                .to_owned(),
            Vec::new(),
        ),
    ];
    if cfg!(feature = "letterhead-redraw") {
        // Shadings, patterns, soft masks, blend modes, images, a stencil
        // mask and a Type 3 font, drawn again for PDF/A.
        documents.push((
            LETTERHEAD_REDRAW,
            format!(
                r#"{{"v":1,{META},"standards":["pdf-a-3b"],"pages":[{{"letterhead":{{"asset":0}},"children":[{{"t":"text","text":"Dear customer"}}]}}]}}"#
            ),
            vec![fixture("pdf/letterhead-features.pdf")],
        ));
    }
    documents
}

/// The documents this build does not render; their files stay as they are.
fn unrendered() -> Vec<&'static str> {
    if cfg!(feature = "letterhead-redraw") {
        Vec::new()
    } else {
        vec![LETTERHEAD_REDRAW]
    }
}

fn rendered() -> Vec<Document> {
    let corpus_engine = documents_engine();
    let mut documents: Vec<Document> = corpus_documents()
        .iter()
        .map(|document| Document {
            name: document.name.clone(),
            pdf: corpus_engine
                .render(document.input())
                .unwrap_or_else(|error| panic!("{}: {error}", document.name)),
        })
        .collect();
    let feature_engine = engine();
    for (name, json, assets) in feature_documents() {
        let pdf = feature_engine
            .render(RenderInput::new(json.as_bytes()).with_assets(assets))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        documents.push(Document {
            name: name.to_owned(),
            pdf,
        });
    }
    documents
}

/// `sha256sum`-style lines for the rendered documents, keeping the lines of
/// the documents this build does not render from `previous`.
fn fingerprints(documents: &[Document], previous: &str) -> String {
    let unrendered = unrendered();
    let mut lines: BTreeMap<String, String> = previous
        .lines()
        .filter_map(|line| {
            let name = line.split_whitespace().next()?;
            unrendered
                .contains(&name)
                .then(|| (name.to_owned(), line.to_owned()))
        })
        .collect();
    for document in documents {
        lines.insert(
            document.name.clone(),
            format!(
                "{} {} {}",
                document.name,
                document.pdf.len(),
                sha256_hex(&document.pdf)
            ),
        );
    }
    let mut out = String::new();
    for line in lines.values() {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Compares `actual` with the file at `path`, or writes it when updating.
fn compare(path: &Path, actual: &str, update: bool, failures: &mut Vec<String>) {
    let expected = std::fs::read_to_string(path).ok();
    if expected.as_deref() == Some(actual) {
        return;
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    if update {
        std::fs::write(path, actual).unwrap_or_else(|error| panic!("write {name}: {error}"));
        return;
    }
    failures.push(match expected {
        Some(expected) => format!("{name}\n{}", diff(&expected, actual)),
        None => format!("{name} is missing"),
    });
}

/// The changed lines between `expected` and `actual` with some context, as
/// the display-list snapshots show them.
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
        if !changed.iter().any(|&change| change.abs_diff(k) <= CONTEXT) {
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

#[test]
fn pdf_structure_matches_the_snapshots() {
    let update = std::env::var_os(UPDATE_VARIABLE).is_some_and(|value| value == "1");
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pdf-structure");
    if update {
        std::fs::create_dir_all(&directory).expect("create tests/pdf-structure");
    }
    let documents = rendered();
    let mut failures = Vec::new();
    for document in &documents {
        let path = directory.join(format!("{}.txt", document.name));
        compare(
            &path,
            &describe(&document.name, &document.pdf),
            update,
            &mut failures,
        );
    }
    let fingerprints_path = directory.join(FINGERPRINTS);
    let previous = std::fs::read_to_string(&fingerprints_path).unwrap_or_default();
    compare(
        &fingerprints_path,
        &fingerprints(&documents, &previous),
        update,
        &mut failures,
    );

    let mut files: Vec<String> = documents
        .iter()
        .map(|document| format!("{}.txt", document.name))
        .chain(unrendered().into_iter().map(|name| format!("{name}.txt")))
        .collect();
    files.push(FINGERPRINTS.to_owned());
    let mut stale: Vec<PathBuf> = std::fs::read_dir(&directory)
        .map(|entries| {
            entries
                .map(|entry| entry.expect("directory entry").path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_none_or(|name| !files.iter().any(|file| file == name))
                })
                .collect()
        })
        .unwrap_or_default();
    stale.sort();
    for path in stale {
        if update {
            std::fs::remove_file(&path).expect("remove a stale snapshot");
        } else {
            failures.push(format!("stale snapshot {}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "PDF structure snapshots differ (- snapshot, + actual):\n\n{}\nIf the change is intended, \
         run `bun run test:pdf-structure:update` (or set {UPDATE_VARIABLE}=1) and commit the files.",
        failures.join("\n")
    );
}

/// The same page written with other object numbers, another font resource
/// name, a compressed content stream and other number formats.
#[test]
fn descriptions_leave_out_what_only_the_writer_chooses() {
    let first = pdf_of(&[
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>"
            .to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/ABCDEF+Helvetica>>".to_vec(),
        stream("", b"BT /F1 12 Tf 20 100 Td (Hi) Tj ET"),
    ]);
    let second = pdf_of(&[
        b"<</Type/Catalog/Pages 3 0 R>>".to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/GHIJKL+Helvetica>>".to_vec(),
        b"<</Type/Pages/Kids[5 0 R]/Count 1>>".to_vec(),
        flate_stream("", b"BT /Fx 12 Tf 20 100 Td (Hi) Tj ET"),
        b"<</Type/Page/Parent 3 0 R/MediaBox[0.0 0 200.0004 200]/Resources<</Font<</Fx 2 0 R>>>>/Contents 4 0 R>>"
            .to_vec(),
    ]);
    let description = describe("hello", &first);
    assert_eq!(description, describe("hello", &second));
    for expected in [
        "/MediaBox [0 0 200 200]",
        "/BaseFont /SUBSET+Helvetica",
        "/Contents content",
        "\"Hi\"",
    ] {
        assert!(description.contains(expected), "{expected}:\n{description}");
    }
}

/// An object reached twice is described once and labelled.
#[test]
fn shared_objects_are_labelled_where_they_are_first_described() {
    let pdf = pdf_of(&[
        b"<</Type/Catalog/Pages 2 0 R/Extra[4 0 R 4 0 R]>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 10 10]>>".to_vec(),
        b"<</Answer 42/Page 3 0 R>>".to_vec(),
    ]);
    let description = describe("shared", &pdf);
    assert!(
        description
            .contains("  /Extra\n    - @1\n      /Answer 42\n      /Page page 1\n    - @1\n"),
        "{description}"
    );
}

#[test]
fn sha256_matches_the_fips_examples() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}
