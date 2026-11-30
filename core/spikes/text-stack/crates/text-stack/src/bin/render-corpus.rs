//! Renders the corpus with both variants side by side into
//! `core/target/spikes/text-stack/corpus.pdf` for visual inspection.

use std::path::Path;

use text_stack::corpus::{FONT_SIZE, SAMPLES};
use text_stack::fonts::{EMOJI, FontLibrary, SANS};
use text_stack::model::ParagraphStyle;
use text_stack::own_variant::OwnShaper;
use text_stack::parley_variant::ParleyShaper;
use text_stack::pdf::{PdfFonts, draw_paragraph, render_pages};
use text_stack::{Breaker, LaidOut, lay_out};

struct Block {
    label: LaidOut,
    columns: [LaidOut; 2],
    width: f32,
}

fn main() -> Result<(), String> {
    let library = FontLibrary::load_default()?;
    let fonts = PdfFonts::new(&library)?;
    let mut parley = ParleyShaper::new(&library);
    let mut own = OwnShaper::new(&library);
    let label_stack = [SANS, EMOJI];
    let label_style = ParagraphStyle {
        font_size: 8.0,
        fonts: &label_stack,
        emoji_font: None,
        language: "en",
        rtl: Some(false),
    };

    let mut blocks = Vec::new();
    for sample in &SAMPLES {
        let stack = sample.font_stack();
        let style = sample.style(&stack);
        let breakers = if sample.name.contains("hyphenation") {
            vec![Breaker::Greedy, Breaker::Optimal]
        } else {
            vec![Breaker::Greedy]
        };
        for breaker in breakers {
            let label = format!(
                "{} ({breaker:?}) | left: option C parley_engine | right: option B own pipeline",
                sample.name
            );
            blocks.push(Block {
                label: lay_out(&mut own, &label, &label_style, 520.0, Breaker::Greedy),
                columns: [
                    lay_out(&mut parley, sample.text, &style, sample.width, breaker),
                    lay_out(&mut own, sample.text, &style, sample.width, breaker),
                ],
                width: sample.width,
            });
        }
    }

    // Two blocks per row height estimate; paginate by measured heights.
    let mut pages: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut y = 40.0;
    for (index, block) in blocks.iter().enumerate() {
        let height = 8.0 * 1.6
            + block.columns[0]
                .lines
                .iter()
                .map(|line| line.height())
                .sum::<f32>()
                .max(
                    block.columns[1]
                        .lines
                        .iter()
                        .map(|line| line.height())
                        .sum(),
                )
            + 18.0;
        if y + height > 800.0 {
            pages.push(Vec::new());
            y = 40.0;
        }
        if let Some(page) = pages.last_mut() {
            page.push((index, y));
        }
        y += height;
    }

    let pdf = render_pages(pages.len(), |page, surface| {
        for &(index, y) in &pages[page] {
            let block = &blocks[index];
            let label_height = draw_paragraph(
                surface,
                &fonts,
                &block.label.paragraph,
                &block.label.lines,
                (40.0, y),
                520.0,
            );
            for (column, laid_out) in block.columns.iter().enumerate() {
                let x = 40.0 + column as f32 * (block.width + 40.0);
                draw_paragraph(
                    surface,
                    &fonts,
                    &laid_out.paragraph,
                    &laid_out.lines,
                    (x, y + label_height + 4.0),
                    block.width,
                );
            }
        }
    })?;
    let out = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../target/spikes/text-stack/corpus.pdf");
    std::fs::write(&out, &pdf).map_err(|error| format!("{}: {error}", out.display()))?;
    println!(
        "wrote {} ({} bytes, font size {FONT_SIZE} pt)",
        out.display(),
        pdf.len()
    );
    Ok(())
}
