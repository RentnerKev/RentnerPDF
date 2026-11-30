//! Throughput: shaping and line breaking of 1,000 paragraphs per variant.
//!
//! Run in release mode: `cargo run --release --bin bench`. Prints the fastest
//! and the median of several passes after a warm-up pass (fonts and shape
//! plans cached).

use std::hint::black_box;
use std::time::{Duration, Instant};

use text_stack::breaking::{
    HyphenGlyphs, Hyphenator, HypherHyphenator, OptimalParams, break_greedy, break_optimal,
    breakpoints, layout_lines,
};
use text_stack::corpus::{BUSINESS_PARAGRAPHS, FONT_SIZE, SAMPLES};
use text_stack::fonts::{EMOJI, FALLBACKS, FontLibrary, SANS};
use text_stack::model::{FontId, ParagraphShaper, ParagraphStyle, ShapedParagraph};
use text_stack::own_variant::OwnShaper;
use text_stack::parley_variant::ParleyShaper;

const PARAGRAPHS: usize = 1_000;
const PASSES: usize = 15;

struct Input {
    text: &'static str,
    language: &'static str,
    stack: Vec<FontId>,
    width: f32,
}

fn business_set() -> Vec<Input> {
    let mut stack = vec![SANS];
    stack.extend(FALLBACKS.iter().copied().filter(|&id| id != SANS));
    (0..PARAGRAPHS)
        .map(|index| {
            let (language, text) = BUSINESS_PARAGRAPHS[index % BUSINESS_PARAGRAPHS.len()];
            Input {
                text,
                language,
                stack: stack.clone(),
                width: 300.0,
            }
        })
        .collect()
}

fn multi_script_set() -> Vec<Input> {
    (0..PARAGRAPHS)
        .map(|index| {
            let sample = &SAMPLES[index % SAMPLES.len()];
            Input {
                text: sample.text,
                language: sample.language,
                stack: sample.font_stack(),
                width: sample.width,
            }
        })
        .collect()
}

fn style(input: &Input) -> ParagraphStyle<'_> {
    ParagraphStyle {
        font_size: FONT_SIZE,
        fonts: &input.stack,
        emoji_font: Some(EMOJI),
        language: input.language,
        rtl: None,
    }
}

/// Fastest and median pass.
struct Timing {
    best: Duration,
    median: Duration,
}

fn measure(mut pass: impl FnMut()) -> Timing {
    pass();
    let mut samples: Vec<Duration> = (0..PASSES)
        .map(|_| {
            let start = Instant::now();
            pass();
            start.elapsed()
        })
        .collect();
    samples.sort_unstable();
    Timing {
        best: samples[0],
        median: samples[samples.len() / 2],
    }
}

fn report(set: &str, variant: &str, phase: &str, time: Timing, chars: usize) {
    let millis = |duration: Duration| duration.as_secs_f64() * 1_000.0;
    println!(
        "| {set} | {variant} | {phase} | {:.1} | {:.1} | {:.1} | {:.1} |",
        millis(time.best),
        millis(time.median),
        millis(time.best) * 1_000.0 / PARAGRAPHS as f64,
        chars as f64 / time.best.as_secs_f64() / 1.0e6,
    );
}

fn bench_set(set: &str, inputs: &[Input], library: &FontLibrary) {
    let chars: usize = inputs.iter().map(|input| input.text.chars().count()).sum();
    let mut parley = ParleyShaper::new(library);
    let mut own = OwnShaper::new(library);

    let time = measure(|| {
        for input in inputs {
            black_box(parley.shape_engine_only(input.text, &style(input)));
        }
    });
    report(set, "C parley_engine", "shape (engine only)", time, chars);

    let shapers: [&mut dyn ParagraphShaper; 2] = [&mut parley, &mut own];
    let mut shaped: Vec<ShapedParagraph> = Vec::new();
    for shaper in shapers {
        let label = if shaper.name() == "parley_engine" {
            "C parley_engine"
        } else {
            "B own pipeline"
        };
        let time = measure(|| {
            for input in inputs {
                black_box(shaper.shape(input.text, &style(input)));
            }
        });
        report(set, label, "shape (into model)", time, chars);
        shaped = inputs
            .iter()
            .map(|input| shaper.shape(input.text, &style(input)))
            .collect();
    }

    // Breaking is variant-independent: it only reads the shared model.
    let hyphens: Vec<HyphenGlyphs> = shaped
        .iter()
        .map(|paragraph| own.hyphen_glyphs(paragraph))
        .collect();
    let hyphenators: Vec<Option<HypherHyphenator>> = inputs
        .iter()
        .map(|input| HypherHyphenator::for_language(input.language))
        .collect();
    let hyphenator = |index: usize| hyphenators[index].as_ref().map(|h| h as &dyn Hyphenator);
    let time = measure(|| {
        for (index, paragraph) in shaped.iter().enumerate() {
            let (points, _) = breakpoints(paragraph, hyphenator(index));
            let lines = break_greedy(paragraph, &points, &hyphens[index], inputs[index].width);
            black_box(layout_lines(paragraph, &lines, &hyphens[index]));
        }
    });
    report(set, "shared", "break greedy + hyphenation", time, chars);
    let params = OptimalParams::default();
    let time = measure(|| {
        for (index, paragraph) in shaped.iter().enumerate() {
            let (points, _) = breakpoints(paragraph, hyphenator(index));
            let lines = break_optimal(
                paragraph,
                &points,
                &hyphens[index],
                inputs[index].width,
                &params,
            );
            black_box(layout_lines(paragraph, &lines, &hyphens[index]));
        }
    });
    report(set, "shared", "break optimal + hyphenation", time, chars);
}

fn main() -> Result<(), String> {
    let library = FontLibrary::load_default()?;
    println!("{PARAGRAPHS} paragraphs, {PASSES} passes after warm-up");
    println!();
    println!(
        "| Set | Variant | Phase | best ms / 1,000 | median ms / 1,000 | best µs / paragraph | M chars/s (best) |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    bench_set("business (de/en)", &business_set(), &library);
    bench_set("multi-script corpus", &multi_script_set(), &library);
    Ok(())
}
