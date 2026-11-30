#![allow(dead_code, reason = "each test crate uses a different subset")]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test helpers assert invariants"
)]

use std::sync::Arc;

use rentnerpdf_spike_classname_tailwind::{
    Color, ComputedStyle, Direction, NodeContext, StyleEngine, Theme, ThemeCssOptions, ThemeOptions,
};

/// App CSS used by most tests: a brand color in `@theme` like a real project.
pub const APP_CSS: &str = r"
@import 'tailwindcss';
@theme {
    --color-brand: #0f766e;
    --text-title: 1.75rem;
    --text-title--line-height: 1.2;
}
";

pub fn engine() -> StyleEngine {
    let base = Theme::rentnerpdf_default(ThemeOptions::default());
    let extended = base.extend_with_css(APP_CSS, &ThemeCssOptions::default());
    assert!(
        extended.warnings.is_empty(),
        "unexpected theme warnings: {:?}",
        extended.warnings
    );
    StyleEngine::new(extended.theme)
}

/// Style of a node without siblings, LTR.
pub fn style(engine: &StyleEngine, classes: &str) -> ComputedStyle {
    let resolved = engine.parse_uncached(classes);
    assert!(
        resolved.warnings().is_empty(),
        "unexpected warnings for `{classes}`: {:?}",
        resolved.warnings()
    );
    resolved.compute(&NodeContext::default())
}

pub fn row(index: usize, count: usize) -> NodeContext {
    NodeContext::new(index, count, Direction::Ltr)
}

pub fn shared(engine: &StyleEngine, classes: &str, context: NodeContext) -> Arc<ComputedStyle> {
    engine.parse(classes).resolve(&context)
}

pub fn hex(color: Option<Color>) -> String {
    match color {
        Some(Color::Rgba(rgba)) => rgba.to_hex(),
        other => panic!("expected an sRGB color, got {other:?}"),
    }
}

pub fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-3,
        "expected {expected}, got {actual}"
    );
}
