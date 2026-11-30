//! Reads class names (one per line) from stdin and prints coverage per
//! utility family. Fed with Tailwind's own class list by
//! `web/spikes/classname-tailwind/tooling/class-coverage.ts`.
//!
//! Run: `bun tooling/class-coverage.ts | cargo run --example classify`

use std::collections::BTreeMap;
use std::io::{BufRead, stdin};

use rentnerpdf_spike_classname_tailwind::support::Support;
use rentnerpdf_spike_classname_tailwind::{StyleEngine, Theme, ThemeOptions};

#[derive(Default)]
struct Counts {
    supported: usize,
    unsupported: usize,
    no_effect: usize,
    unknown: usize,
    unknown_examples: Vec<String>,
}

/// Groups `bg-red-500` under `bg`, `break-inside-avoid` under `break`.
fn family(class: &str) -> &str {
    let class = class.trim_start_matches('-');
    class.split('-').next().unwrap_or(class)
}

fn main() {
    let engine = StyleEngine::new(Theme::rentnerpdf_default(ThemeOptions::default()));
    let mut families: BTreeMap<String, Counts> = BTreeMap::new();
    let mut total = Counts::default();
    for line in stdin().lock().lines().map_while(Result::ok) {
        let class = line.trim();
        if class.is_empty() {
            continue;
        }
        let support = Support::of(&engine.parse_uncached(class));
        let counts = families.entry(family(class).to_owned()).or_default();
        for target in [&mut *counts, &mut total] {
            match support {
                Support::Supported => target.supported += 1,
                Support::Unsupported | Support::IgnoredVariant => target.unsupported += 1,
                Support::NoEffect => target.no_effect += 1,
                Support::Unknown => {
                    target.unknown += 1;
                    if target.unknown_examples.len() < 4 {
                        target.unknown_examples.push(class.to_owned());
                    }
                }
            }
        }
    }
    let all = total.supported + total.unsupported + total.no_effect + total.unknown;
    println!(
        "Total {all}: supported {}, unsupported {}, no effect {}, unknown {}",
        total.supported, total.unsupported, total.no_effect, total.unknown
    );
    println!("\n| Family | Supported | Unsupported | No effect | Unknown | Unknown examples |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for (name, counts) in &families {
        println!(
            "| `{name}` | {} | {} | {} | {} | {} |",
            counts.supported,
            counts.unsupported,
            counts.no_effect,
            counts.unknown,
            counts.unknown_examples.join(", ")
        );
    }
}
