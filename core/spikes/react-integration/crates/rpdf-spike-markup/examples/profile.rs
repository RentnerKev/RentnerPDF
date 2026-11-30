//! Times the decoder phases for a markup or JSON file: `cargo run --release --example profile -- <file>`.

use std::time::Instant;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: profile <file.html|file.json>");
    let bytes = std::fs::read(&path).expect("readable file");
    let rounds = 20;
    let mut best = [f64::MAX; 3];
    for _ in 0..rounds {
        let started = Instant::now();
        let document = if path.ends_with(".json") {
            rpdf_spike_markup::ir::decode::document_from_json(std::str::from_utf8(&bytes).unwrap())
                .unwrap()
        } else {
            rpdf_spike_markup::markup::parse(&bytes).unwrap()
        };
        let parsed = started.elapsed().as_secs_f64() * 1e3;
        let mut document = document;
        let started = Instant::now();
        rpdf_spike_markup::ir::normalize::normalize(&mut document).unwrap();
        let normalized = started.elapsed().as_secs_f64() * 1e3;
        let started = Instant::now();
        drop(document);
        let dropped = started.elapsed().as_secs_f64() * 1e3;
        for (slot, value) in best.iter_mut().zip([parsed, normalized, dropped]) {
            *slot = slot.min(value);
        }
    }
    println!(
        "{path}: parse {:.2} ms, normalize {:.2} ms, drop {:.2} ms (best of {rounds})",
        best[0], best[1], best[2]
    );
}
