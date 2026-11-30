//! Parse-cost measurements for the spike report.
//!
//! Run: `cargo run --release --example bench`

use std::hint::black_box;
use std::time::{Duration, Instant};

use rentnerpdf_spike_classname_tailwind::{
    Direction, NodeContext, StyleEngine, Theme, ThemeCssOptions, ThemeOptions,
};

const ROWS: usize = 10_000;
const RUNS: usize = 21;

/// A typical invoice table cell.
const ROW_CLASSES: &str = "px-2 py-1 text-sm tabular-nums text-right border-b border-gray-200 odd:bg-gray-50 last:border-b-0";

/// Four templates as `cn()` would produce them (zebra rows, overdue highlight).
const MIXED_CLASSES: [&str; 4] = [
    ROW_CLASSES,
    "px-2 py-1 text-sm tabular-nums text-right border-b border-gray-200 odd:bg-gray-50 last:border-b-0 text-red-600 font-semibold",
    "px-2 py-1 text-sm text-left border-b border-gray-200 odd:bg-gray-50 last:border-b-0",
    "px-2 py-1 text-sm text-left border-b border-gray-200 odd:bg-gray-50 last:border-b-0 italic text-gray-500",
];

const APP_CSS: &str = include_str!("../tests/fixtures/tanstack-dummy-styles.css");
const RENTNER_TABLE: &str = include_str!("../tests/fixtures/rentner-table-theme.css");

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples.get(samples.len() / 2).copied().unwrap_or_default()
}

fn measure(mut run: impl FnMut()) -> Duration {
    run();
    median(
        (0..RUNS)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed()
            })
            .collect(),
    )
}

fn report(name: &str, total: Duration, units: usize) {
    let per_unit = total.as_nanos() as f64 / units as f64;
    println!(
        "| {name} | {:.3} ms | {per_unit:.0} ns |",
        total.as_secs_f64() * 1e3
    );
}

fn context(row: usize) -> NodeContext {
    NodeContext::new(row, ROWS, Direction::Ltr)
}

fn main() {
    println!("| Measurement | Median total | Per unit |");
    println!("| --- | --- | --- |");

    let options = ThemeOptions::default();
    report(
        "Theme: Tailwind default (288 colors)",
        measure(|| {
            black_box(Theme::tailwind_default(options));
        }),
        1,
    );
    report(
        "Theme: RentnerPDF default",
        measure(|| {
            black_box(Theme::rentnerpdf_default(options));
        }),
        1,
    );
    let base = Theme::rentnerpdf_default(options);
    let app_css = format!("{APP_CSS}\n{RENTNER_TABLE}");
    report(
        "themeFromCss: TanstackDummy + RentnerTable",
        measure(|| {
            black_box(base.extend_with_css(&app_css, &ThemeCssOptions::default()));
        }),
        1,
    );
    let theme = base
        .extend_with_css(&app_css, &ThemeCssOptions::default())
        .theme;

    let engine = StyleEngine::new(theme.clone());
    report(
        "10k rows, same classes, uncached parse + compute",
        measure(|| {
            for row in 0..ROWS {
                let resolved = engine.parse_uncached(black_box(ROW_CLASSES));
                black_box(resolved.compute(&context(row)));
            }
        }),
        ROWS,
    );
    report(
        "10k rows, same classes, per-token cache + compute",
        measure(|| {
            for row in 0..ROWS {
                let resolved = engine.parse_token_cached(black_box(ROW_CLASSES));
                black_box(resolved.compute(&context(row)));
            }
        }),
        ROWS,
    );
    report(
        "10k rows, same classes, string cache + shared style",
        measure(|| {
            for row in 0..ROWS {
                let resolved = engine.parse(black_box(ROW_CLASSES));
                black_box(resolved.resolve(&context(row)));
            }
        }),
        ROWS,
    );
    report(
        "10k rows, 4 templates, uncached",
        measure(|| {
            for (row, classes) in (0..ROWS).zip(MIXED_CLASSES.iter().cycle()) {
                let resolved = engine.parse_uncached(black_box(classes));
                black_box(resolved.compute(&context(row)));
            }
        }),
        ROWS,
    );
    report(
        "10k rows, 4 templates, string cache + shared style",
        measure(|| {
            for (row, classes) in (0..ROWS).zip(MIXED_CLASSES.iter().cycle()) {
                let resolved = engine.parse(black_box(classes));
                black_box(resolved.resolve(&context(row)));
            }
        }),
        ROWS,
    );
    let parsed = engine.parse_uncached(ROW_CLASSES);
    report(
        "10k rows, compute only (parsed once, no memo)",
        measure(|| {
            for row in 0..ROWS {
                black_box(parsed.compute(&context(row)));
            }
        }),
        ROWS,
    );
    report(
        "Engine creation (registry + theme clone)",
        measure(|| {
            black_box(StyleEngine::new(theme.clone()));
        }),
        1,
    );
    let tokens = ROW_CLASSES.split_whitespace().count();
    report(
        "Single uncached parse, per class token",
        measure(|| {
            for _ in 0..1_000 {
                black_box(engine.parse_uncached(black_box(ROW_CLASSES)));
            }
        }),
        1_000 * tokens,
    );
}
