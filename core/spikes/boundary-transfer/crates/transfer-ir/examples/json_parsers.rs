//! Native microbenchmark: serde_json, sonic-rs and simd-json driving the
//! same IR decoder. Input: NDJSON files (one document per line) written by
//! `bun src/bench/run.ts parsers` in web/spikes/boundary-transfer.
//!
//! ```text
//! cargo run --release --example json_parsers --features json-parsers -- <file.ndjson>...
//! ```
//!
//! Prints one `RESULT <json>` line with median and p95 per file and parser.

use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

use transfer_ir::{DecodeError, consume, decode_json, decode_json_simd, decode_json_sonic};

const WARMUP_RUNS: usize = 5;
const MIN_RUNS: usize = 30;
const MIN_TIME: Duration = Duration::from_secs(2);

/// Times `run` on a fresh input from `setup` (setup is not timed).
fn measure<I>(mut setup: impl FnMut() -> I, mut run: impl FnMut(I) -> f64) -> (f64, f64) {
    for _ in 0..WARMUP_RUNS {
        black_box(run(setup()));
    }
    let mut samples = Vec::new();
    let started = Instant::now();
    while samples.len() < MIN_RUNS || started.elapsed() < MIN_TIME {
        let input = setup();
        let start = Instant::now();
        black_box(run(input));
        samples.push(start.elapsed().as_secs_f64() * 1e3);
    }
    samples.sort_by(f64::total_cmp);
    let p95 = (samples.len() * 95).div_ceil(100) - 1;
    (samples[samples.len() / 2], samples[p95])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut results = Vec::new();
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path)?;
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        let name = Path::new(&path)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("input");

        // All parsers must produce the same IR before their speed counts.
        for line in &lines {
            let expected = decode_json(line)?;
            if decode_json_sonic(line)? != expected {
                return Err(format!("sonic-rs differs on {name}").into());
            }
            let mut bytes = line.as_bytes().to_vec();
            if decode_json_simd(&mut bytes)? != expected {
                return Err(format!("simd-json differs on {name}").into());
            }
        }

        let checksum = |document: Result<transfer_ir::Document<'_>, DecodeError>| {
            document.map_or(f64::NAN, |document| consume(&document).checksum())
        };
        let serde = measure(
            || (),
            |()| lines.iter().map(|line| checksum(decode_json(line))).sum(),
        );
        let sonic = measure(
            || (),
            |()| {
                lines
                    .iter()
                    .map(|line| checksum(decode_json_sonic(line)))
                    .sum()
            },
        );
        // simd-json unescapes in place, so every run gets fresh copies
        // (copying is not timed: an owned napi string could be parsed in place).
        let simd = measure(
            || {
                lines
                    .iter()
                    .map(|line| line.as_bytes().to_vec())
                    .collect::<Vec<_>>()
            },
            |mut copies| {
                copies
                    .iter_mut()
                    .map(|bytes| checksum(decode_json_simd(bytes)))
                    .sum()
            },
        );
        let bytes: usize = lines.iter().map(|line| line.len()).sum();
        for (parser, (median, p95)) in [
            ("serde_json", serde),
            ("sonic-rs", sonic),
            ("simd-json", simd),
        ] {
            results.push(format!(
                r#"{{"input":"{name}","bytes":{bytes},"parser":"{parser}","medianMs":{median},"p95Ms":{p95}}}"#
            ));
        }
    }
    println!("RESULT [{}]", results.join(","));
    Ok(())
}
