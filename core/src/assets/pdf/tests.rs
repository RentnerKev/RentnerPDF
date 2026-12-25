use super::{Arc, ErrorCode, read};
use crate::{Engine, EngineOptions, Limits, RenderInput};

#[test]
fn cold_survey_records_the_plain_letterhead_before_the_first_painter()
-> Result<(), Box<dyn std::error::Error>> {
    let mut options = EngineOptions {
        fonts: vec![include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()],
        ..EngineOptions::default()
    };
    let engine = Engine::new(options.clone())?;
    options.cache.max_image_bytes = 0;
    let uncached = Engine::new(options)?;
    let source = br#"{"v":1,"pages":[{"children":[{"t":"view","className":"h-4 bg-blue-500"},{"t":"text","text":"AC"}]}]}"#;
    let brief = engine.render(RenderInput::new(source))?;
    let asset = read(Arc::new(brief.clone()), u64::MAX, u64::MAX)?;
    asset.enable_replay();
    assert!(asset.redraw_facts(0, 0, 0).is_err());
    assert!(asset.replay.get(0).is_none());
    let (facts, pending) = asset.redraw_facts(0, u64::MAX, u64::MAX)?;
    assert!(facts.problem.is_none());
    assert_eq!(facts.pixels, 0);
    let recording = pending.ok_or("short letterhead should have a bounded recording")?;
    assert!(asset.replay.get(0).is_none());
    recording.publish();
    assert!(asset.replay.get(0).is_some());

    let doc = br#"{"v":1,"meta":{"title":"Letter","lang":"en","creationDate":"2026-12-01T08:30:00Z"},"standards":["pdf-a-3b"],"pages":[{"letterhead":{"asset":0}}]}"#;
    let input = || RenderInput::new(doc).with_assets(vec![brief.clone()]);
    let expected = uncached.render(input())?;
    assert!(engine.render(input())? == expected);
    assert!(engine.render(input())? == expected);
    Ok(())
}

#[test]
fn cold_survey_leaves_feature_pages_to_the_existing_painter()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = include_bytes!("../../../../fixtures/pdf/letterhead-features.pdf");
    let asset = read(Arc::new(bytes.to_vec()), u64::MAX, u64::MAX)?;
    asset.enable_replay();
    let (facts, pending) = asset.redraw_facts(0, u64::MAX, u64::MAX)?;
    assert!(facts.pixels > 0);
    assert!(pending.is_none());
    assert!(asset.replay.claim(0).is_some());
    Ok(())
}

#[test]
#[allow(clippy::expect_used, reason = "the fixture and options are valid")]
fn redrawing_counts_against_the_letterhead_budget() {
    let letterhead = include_bytes!("../../../../fixtures/pdf/letterhead-features.pdf").to_vec();
    let cap = 1 << 20;
    let asset = read(Arc::new(letterhead.clone()), cap, cap).expect("parsed letterhead");
    // Leave the redraw with no remaining work after parsing and reading the content.
    let without_redraw = asset.parse_work()
        + asset
            .content_work(0, cap, cap, false)
            .expect("letterhead content fits the budget");
    let engine = Engine::new(EngineOptions {
        fonts: vec![include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()],
        limits: Limits {
            max_letterhead_parse_bytes: without_redraw,
            ..Limits::default()
        },
        ..EngineOptions::default()
    })
    .expect("engine");
    let input = br#"{
            "v": 1,
            "meta": {"title":"Letter","lang":"en","creationDate":"2026-12-01T08:30:00Z"},
            "standards": ["pdf-a-3b"],
            "pages": [{"letterhead":{"asset":0},"children":[{"t":"text","text":"Dear customer"}]}]
        }"#;
    let error = engine
        .render(RenderInput::new(input).with_assets(vec![letterhead]))
        .expect_err("the redraw needs additional work");
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    assert_eq!(error.path(), Some("pages[0].letterhead"));
}
