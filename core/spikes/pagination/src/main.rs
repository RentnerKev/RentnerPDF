//! CLI for Spike A.
//! `pagination-spike-cli demo <file.pdf>` renders the account statement sample;
//! `pagination-spike-cli bench` times pagination of large documents.

use std::process::ExitCode;
use std::time::Instant;

use pagination_spike::{Document, PlacedKind, paginate, render::render, samples};

fn bench(name: &str, document: &Document) -> Result<(), String> {
    let start = Instant::now();
    let layout = paginate(document).map_err(|error| format!("{error:?}"))?;
    let elapsed = start.elapsed();
    let fragments: usize = layout.pages.iter().map(|page| page.fragments.len()).sum();
    println!(
        "{name}: pages={} fragments={fragments} millis={:.1} per_page_micros={:.1}",
        layout.pages.len(),
        elapsed.as_secs_f64() * 1000.0,
        elapsed.as_secs_f64() * 1e6 / layout.pages.len() as f64
    );
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [command, file] if command == "demo" => {
            let document = samples::account_statement();
            let layout = paginate(&document).map_err(|error| format!("{error:?}"))?;
            for diagnostic in &layout.diagnostics {
                println!(
                    "page {}: item {} -> {:?}",
                    diagnostic.page, diagnostic.item, diagnostic.reason
                );
            }
            for page in &layout.pages {
                let carried = page
                    .fragments
                    .iter()
                    .find_map(|fragment| match fragment.kind {
                        PlacedKind::CarriedForward { cents, .. } => Some(cents),
                        _ => None,
                    });
                if let Some(cents) = carried {
                    println!(
                        "page {}: carried forward {}",
                        page.number,
                        pagination_spike::format_euro(cents)
                    );
                }
            }
            let pdf = render(&layout, &document.page)?;
            std::fs::write(file, &pdf).map_err(|error| error.to_string())?;
            println!("{file}: {} pages, {} bytes", layout.pages.len(), pdf.len());
            Ok(())
        }
        [command] if command == "bench" => {
            bench("account statement", &samples::account_statement())?;
            bench("table 10,000 rows", &samples::large_table(10_000))?;
            bench("table 100,000 rows", &samples::large_table(100_000))?;
            bench("report ~1,000 pages", &samples::long_report(1_000))?;
            bench("report ~5,000 pages", &samples::long_report(5_000))?;
            Ok(())
        }
        _ => Err("usage: pagination-spike-cli demo <file.pdf> | bench".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
