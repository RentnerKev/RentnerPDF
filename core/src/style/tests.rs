//! Tests for the private class parser, cascade, units, colors and theme
//! (colocated, see 08 – Testing). The engine-level behaviour (warnings,
//! `strict`, layout effects) is tested through the public API in `tests/style.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

mod alignment;
mod aspect_ratio;
mod between;
mod border_collapse;
mod cascade;
mod colors;
mod columns;
mod coverage;
mod decorations;
mod fonts;
mod gradients;
mod indent;
mod inline;
mod lists;
mod merge_fixture;
mod outline;
mod robustness;
mod shadows;
mod support_matrix;
mod theme;
mod theme_properties;
mod transforms;
mod units;
mod warnings;

use std::sync::Arc;

use super::StyleSystem;
use super::class_list::ClassIssue;
use super::color::Color;
use super::computed::ComputedStyle;
use super::decl::Direction;
use super::theme::Theme;
use super::units::UnitContext;
use super::variant::NodeContext;

/// App CSS like a real project's `@theme`: a brand color and a custom size.
const APP_CSS: &str = "
@theme {
    --color-brand: #0f766e;
    --text-title: 1.75rem;
    --text-title--line-height: 1.2;
}
";

/// The built-in theme only, as engines use it.
fn system() -> StyleSystem {
    StyleSystem::new()
}

/// The built-in theme plus [`APP_CSS`].
fn app_system() -> StyleSystem {
    let (theme, issues) = Theme::from_sources(UnitContext::default(), &[APP_CSS]);
    assert!(issues.is_empty(), "unexpected theme issues: {issues:?}");
    StyleSystem::with_theme(Arc::new(theme))
}

/// The class rules' style for a node without siblings; fails on any warning.
fn style(system: &StyleSystem, classes: &str) -> ComputedStyle {
    let list = system.class_list(classes);
    assert!(
        list.issues().is_empty(),
        "unexpected issues for `{classes}`: {:?}",
        list.issues()
    );
    list.compute(&NodeContext::default(), &[])
}

fn issues(system: &StyleSystem, classes: &str) -> Vec<ClassIssue> {
    system.class_list(classes).issues().to_vec()
}

/// The only issue of a class list.
fn issue(system: &StyleSystem, classes: &str) -> ClassIssue {
    let mut issues = issues(system, classes);
    assert_eq!(issues.len(), 1, "`{classes}`: {issues:?}");
    issues.remove(0)
}

/// Row `index` of `count` siblings, left to right.
fn row(index: usize, count: usize) -> NodeContext {
    NodeContext::new(index, count, Direction::Ltr)
}

fn hex(color: Option<Color>) -> String {
    match color {
        Some(Color::Rgba(rgba)) => rgba.to_hex(),
        other => panic!("expected an sRGB color, got {other:?}"),
    }
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-3,
        "expected {expected}, got {actual}"
    );
}
