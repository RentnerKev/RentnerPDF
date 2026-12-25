use super::{MAX_REUSABLE_LANGUAGE_BYTES, SHAPER};
use crate::cancel::CancelToken;
use crate::limits::Limits;
use crate::text::{
    DEFAULT_MAX_RUNS, FontOrigin, FontRegistry, ParagraphStyle, RunBoundary, RunCache,
    StyledTextRun, TextContext, Typesetter,
};

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "the bundled font and the inputs are valid"
)]
fn threads_keep_no_shape_plan_for_a_long_inline_language() {
    let mut fonts = FontRegistry::default();
    fonts
        .register(
            include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
            FontOrigin::User,
        )
        .unwrap();
    // No engine has this id, so the thread's shaping state starts anew.
    fonts.publish_snapshot(u64::MAX, 0);
    let (limits, cancel) = (Limits::default(), CancelToken::new());
    let runs = RunCache::new(DEFAULT_MAX_RUNS);
    let mut typesetter = Typesetter::new(TextContext {
        fonts: &fonts,
        runs: &runs,
        limits: &limits,
        cancel: &cancel,
        progress: &crate::progress::NO_PROGRESS,
        hyphenation: None,
    });
    // The paragraph's language is short; the inline run's is not.
    let paragraph = ParagraphStyle::default();
    let span = ParagraphStyle {
        language: Some(format!("x-{}", "a".repeat(MAX_REUSABLE_LANGUAGE_BYTES))),
        ..ParagraphStyle::default()
    };
    let (chain, span_chain) = (fonts.font_chain(&paragraph), fonts.font_chain(&span));
    let boundary = RunBoundary {
        wraps: true,
        depth: 0,
    };
    let text = "short text";
    let inline = [
        StyledTextRun {
            end: 6,
            index: 0,
            style: &paragraph,
            chain: &chain,
            boundary,
        },
        StyledTextRun {
            end: text.len(),
            index: 1,
            style: &span,
            chain: &span_chain,
            boundary,
        },
    ];
    typesetter
        .shape_inline(text, &paragraph, &chain, &inline)
        .unwrap();
    SHAPER.with(|slot| {
        let slot = slot.borrow();
        let (_, state) = slot.as_ref().unwrap();
        let plans = &state.scratch.plans;
        assert!(!plans.is_empty());
        assert!(plans.values().all(|(key, _)| {
            key.language
                .as_ref()
                .is_none_or(|language| language.as_str().len() <= MAX_REUSABLE_LANGUAGE_BYTES)
        }));
    });
}
