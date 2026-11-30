//! Differential oracle for RentnerPDF's text pipeline (D-04).
//!
//! For every sample of `fixtures/text/corpus.json`, RentnerPDF lays out the
//! paragraph; parley_engine shapes RentnerPDF's processed text with the same
//! fonts and fallback policy. The oracle compares, per cluster, the text
//! range, glyph ids, advance, bidi level, font and break opportunity, then
//! the greedy line breaks (computed here independently on Parley's
//! clusters). Any difference fails the run.

mod parley;

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rentnerpdf::text::{Paragraph, ParagraphStyle};
use rentnerpdf::{Engine, EngineOptions};

/// Advances may differ by this much (points) through float rounding.
const ADVANCE_TOLERANCE: f32 = 0.01;

/// One cluster in the representation both sides are converted into.
#[derive(Debug, Clone, PartialEq)]
pub struct Cluster {
    pub text: Range<usize>,
    /// Glyph ids in paint order.
    pub glyphs: Vec<u32>,
    /// Advance in points.
    pub advance: f32,
    pub break_before: bool,
    pub hard_break: bool,
    pub hanging: bool,
    pub level: u8,
    /// Index of the font in the corpus font list.
    pub font: usize,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Corpus {
    font_size: f32,
    fonts: Vec<String>,
    samples: Vec<Sample>,
}

#[derive(serde::Deserialize)]
struct Sample {
    name: String,
    text: String,
    language: Option<String>,
    width: f32,
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let read = |path: PathBuf| {
        std::fs::read(&path).map_err(|error| format!("read {}: {error}", path.display()))
    };
    let corpus: Corpus = serde_json::from_slice(&read(root.join("fixtures/text/corpus.json"))?)
        .map_err(|error| format!("corpus: {error}"))?;
    let fonts = corpus
        .fonts
        .iter()
        .map(|path| read(root.join(path)))
        .collect::<Result<Vec<_>, _>>()?;
    let engine = Engine::new(EngineOptions {
        fonts: fonts.clone(),
        ..EngineOptions::default()
    })
    .map_err(|error| error.to_string())?;
    let mut parley = parley::ParleyShaper::new(&fonts)?;

    println!(
        "{:<26} {:>9} {:>7} {:>7} {:>9} {:>7} {:>6} {:>9}",
        "sample", "clusters", "glyphs", "levels", "advance", "breaks", "fonts", "lines"
    );
    let mut all_equal = true;
    for sample in &corpus.samples {
        let style = ParagraphStyle {
            font_size: corpus.font_size,
            max_width: sample.width,
            language: sample.language.clone(),
            ..ParagraphStyle::default()
        };
        let paragraph = engine
            .layout_paragraph(&sample.text, &style)
            .map_err(|error| format!("{}: {error}", sample.name))?;
        let ours = our_clusters(&paragraph);
        let theirs = parley.shape(
            paragraph.text(),
            sample.language.as_deref(),
            corpus.font_size,
        );
        let report = compare(&ours, &theirs);
        let our_lines: Vec<usize> = paragraph
            .lines()
            .iter()
            .map(|line| line.text().start)
            .collect();
        let their_lines = greedy_line_starts(&theirs, sample.width);
        let lines_equal = our_lines == their_lines;
        println!(
            "{:<26} {:>9} {:>7} {:>7} {:>9} {:>7} {:>6} {:>9}",
            sample.name,
            format!("{}/{}", ours.len(), theirs.len()),
            report.glyphs,
            report.levels,
            format!("{:.4}", report.max_advance_delta),
            report.breaks,
            report.fonts,
            format!(
                "{}/{}{}",
                our_lines.len(),
                their_lines.len(),
                if lines_equal { "" } else { " ≠" }
            ),
        );
        for detail in &report.details {
            println!("    {detail}");
        }
        if !lines_equal {
            println!("    line starts (bytes): ours {our_lines:?}, parley {their_lines:?}");
        }
        all_equal &= report.is_equal() && lines_equal;
    }
    println!(
        "\n{}",
        if all_equal {
            "parley_engine agrees on every sample."
        } else {
            "Differences found (columns count mismatching clusters)."
        }
    );
    Ok(all_equal)
}

fn our_clusters(paragraph: &Paragraph) -> Vec<Cluster> {
    paragraph
        .clusters()
        .iter()
        .map(|cluster| {
            let run = &paragraph.runs()[cluster.run()];
            Cluster {
                text: cluster.text(),
                glyphs: paragraph
                    .cluster_glyphs(cluster)
                    .iter()
                    .map(|glyph| glyph.id())
                    .collect(),
                advance: cluster.advance(),
                break_before: cluster.break_before(),
                hard_break: cluster.is_hard_break(),
                hanging: cluster.is_hanging(),
                level: run.level(),
                font: run.font().index(),
            }
        })
        .collect()
}

#[derive(Default)]
struct Report {
    clusters: usize,
    glyphs: usize,
    levels: usize,
    breaks: usize,
    fonts: usize,
    max_advance_delta: f32,
    details: Vec<String>,
}

impl Report {
    fn is_equal(&self) -> bool {
        self.clusters == 0
            && self.glyphs == 0
            && self.levels == 0
            && self.breaks == 0
            && self.fonts == 0
            && self.max_advance_delta <= ADVANCE_TOLERANCE
    }
}

/// Compares cluster by cluster. A forced break has no glyphs in RentnerPDF's
/// model, so its glyphs, advance and font are not compared.
fn compare(ours: &[Cluster], theirs: &[Cluster]) -> Report {
    let mut report = Report::default();
    let ranges = |clusters: &[Cluster]| {
        clusters
            .iter()
            .map(|cluster| cluster.text.clone())
            .collect::<Vec<_>>()
    };
    if ranges(ours) != ranges(theirs) {
        report.clusters = 1;
        report.details.push(format!(
            "cluster ranges differ: ours {:?}, parley {:?}",
            ranges(ours),
            ranges(theirs)
        ));
        return report;
    }
    for (index, (our, their)) in ours.iter().zip(theirs).enumerate() {
        let mut differs = |count: &mut usize, what: &str| {
            *count += 1;
            report_detail(&mut report.details, index, what, our, their);
        };
        if our.break_before != their.break_before {
            differs(&mut report.breaks, "break opportunity");
        }
        if our.level != their.level {
            differs(&mut report.levels, "bidi level");
        }
        if our.hard_break || their.hard_break {
            if our.hard_break != their.hard_break {
                differs(&mut report.breaks, "forced break");
            }
            continue;
        }
        if our.glyphs != their.glyphs {
            differs(&mut report.glyphs, "glyphs");
        }
        if our.font != their.font {
            differs(&mut report.fonts, "font");
        }
        report.max_advance_delta = report
            .max_advance_delta
            .max((our.advance - their.advance).abs());
    }
    report
}

fn report_detail(
    details: &mut Vec<String>,
    index: usize,
    what: &str,
    our: &Cluster,
    their: &Cluster,
) {
    details.push(format!(
        "cluster {index} {:?}: {what} differs: ours {our:?}, parley {their:?}",
        our.text
    ));
}

/// First-fit line breaking on the reference clusters, written independently
/// of RentnerPDF's breaker: the text is cut into segments at every break
/// opportunity and after every forced break; a segment joins the current line
/// if the line's width without trailing hanging white space still fits, else
/// it starts a new line (an overlong segment overflows its own line). A forced
/// break closes the line, without opening an empty one at the very end.
/// Returns the byte offset where each line starts.
fn greedy_line_starts(clusters: &[Cluster], max_width: f32) -> Vec<usize> {
    let mut segments: Vec<&[Cluster]> = Vec::new();
    let mut start = 0;
    for end in 1..=clusters.len() {
        if end == clusters.len() || clusters[end - 1].hard_break || clusters[end].break_before {
            segments.push(&clusters[start..end]);
            start = end;
        }
    }
    let mut starts = Vec::new();
    // Width of the open line including its trailing white space.
    let mut line: Option<f32> = None;
    for segment in segments {
        let total: f32 = segment.iter().map(|cluster| cluster.advance).sum();
        let visible_len = segment
            .iter()
            .rposition(|cluster| !cluster.hanging)
            .map_or(0, |last| last + 1);
        let visible: f32 = segment[..visible_len]
            .iter()
            .map(|cluster| cluster.advance)
            .sum();
        line = match line {
            Some(width) if width + visible <= max_width + 1e-3 => Some(width + total),
            _ => {
                starts.push(segment[0].text.start);
                Some(total)
            }
        };
        if segment.last().is_some_and(|cluster| cluster.hard_break) {
            line = None;
        }
    }
    starts
}
