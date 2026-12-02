//! Temporary measurement (not committed).
mod common;

use std::time::Instant;

use rentnerpdf::{Engine, EngineOptions, Limits, RenderInput};

fn engine(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![common::noto_sans("NotoSans-Regular.ttf")],
        limits,
        ..EngineOptions::default()
    })
    .expect("engine")
}

fn time(engine: &Engine, name: &str, pdf: Vec<u8>) {
    let json = r#"{"v":0,"pages":[{"letterhead":{"asset":0},"children":[{"t":"text","text":"x"}]}]}"#;
    let size = pdf.len();
    let start = Instant::now();
    let result = engine.render(RenderInput::new(json.as_bytes()).with_assets(vec![pdf]));
    println!(
        "{name}: {size} bytes, {:?}, {:?}",
        start.elapsed(),
        result.map(|pdf| pdf.len()).map_err(|error| error.to_string())
    );
}

#[test]
fn measure() {
    let engine = engine(Limits::default());
    time(&engine, "fixture", common::fixture("pdf/letterhead.pdf"));
    if let Ok(list) = std::env::var("ZZ_FILES") {
        for path in list.split(';').filter(|path| !path.is_empty()) {
            let bytes = std::fs::read(path).expect("read");
            time(&engine, "file", bytes);
        }
    }
    // Comments: every `<<` the repair scan visits probes to the end.
    for kib in [64, 1024] {
        let mut pdf = b"%PDF-1.7\n<<\n".to_vec();
        for _ in 0..(kib * 1024 / 6) {
            pdf.extend_from_slice(b"% <<\n");
        }
        time(&engine, &format!("comments {kib} KiB"), pdf);
    }
}
