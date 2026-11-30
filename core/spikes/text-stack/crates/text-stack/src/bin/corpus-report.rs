//! Prints a per-sample comparison of both variants (Markdown table).

use text_stack::corpus::SAMPLES;
use text_stack::fonts::{CORPUS_FONTS, FontLibrary};
use text_stack::model::{ParagraphShaper, ShapedParagraph};
use text_stack::own_variant::OwnShaper;
use text_stack::parley_variant::ParleyShaper;
use text_stack::{Breaker, lay_out};

/// Glyph ids in logical cluster order (cluster granularity may differ).
fn logical_glyphs(paragraph: &ShapedParagraph) -> Vec<u32> {
    paragraph
        .clusters
        .iter()
        .flat_map(|cluster| {
            paragraph
                .cluster_glyphs(cluster)
                .iter()
                .map(|glyph| glyph.id)
        })
        .collect()
}

fn fonts_used(paragraph: &ShapedParagraph) -> String {
    let mut names: Vec<&str> = paragraph
        .runs
        .iter()
        .map(|run| {
            CORPUS_FONTS[run.font.0 as usize]
                .trim_end_matches(".ttf")
                .trim_end_matches(".otf")
                .trim_end_matches("-Regular")
                .trim_start_matches("Noto")
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

fn main() -> Result<(), String> {
    let library = FontLibrary::load_default()?;
    let mut parley = ParleyShaper::new(&library);
    let mut own = OwnShaper::new(&library);
    println!(
        "| Sample | Runs C/B | Clusters C/B | Glyphs C/B | Same glyph ids | Width C/B (pt) | Lines greedy C/B | Lines optimal C/B | Hyphen points (inside cluster) | Fonts |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for sample in &SAMPLES {
        let stack = sample.font_stack();
        let style = sample.style(&stack);
        let mut results = Vec::new();
        for shaper in [&mut parley as &mut dyn ParagraphShaper, &mut own] {
            let greedy = lay_out(shaper, sample.text, &style, sample.width, Breaker::Greedy);
            let optimal = lay_out(shaper, sample.text, &style, sample.width, Breaker::Optimal);
            greedy
                .paragraph
                .validate()
                .map_err(|error| format!("{} / {}: {error}", sample.name, shaper.name()))?;
            results.push((greedy, optimal));
        }
        let (c, b) = (&results[0], &results[1]);
        let width = |p: &ShapedParagraph| p.width(0..p.clusters.len());
        println!(
            "| {} | {}/{} | {}/{} | {}/{} | {} | {:.2}/{:.2} | {}/{} | {}/{} | {} ({}) | {} |",
            sample.name,
            c.0.paragraph.runs.len(),
            b.0.paragraph.runs.len(),
            c.0.paragraph.clusters.len(),
            b.0.paragraph.clusters.len(),
            c.0.paragraph.glyphs.len(),
            b.0.paragraph.glyphs.len(),
            if logical_glyphs(&c.0.paragraph) == logical_glyphs(&b.0.paragraph) {
                "yes"
            } else {
                "no"
            },
            width(&c.0.paragraph),
            width(&b.0.paragraph),
            c.0.lines.len(),
            b.0.lines.len(),
            c.1.lines.len(),
            b.1.lines.len(),
            b.0.hyphenation.points,
            b.0.hyphenation.inside_cluster,
            fonts_used(&b.0.paragraph),
        );
    }
    Ok(())
}
