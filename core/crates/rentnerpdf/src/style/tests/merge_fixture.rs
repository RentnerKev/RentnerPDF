//! Computed styles must not depend on whether an app runs `twMerge`.
//! `fixtures/classname/tailwind-merge.json` holds tailwind-merge's output for
//! representative class lists (generated in Spike F; the generator returns
//! with the tailwind-merge config in Phase 3).

use serde::Deserialize;

use super::{app_system, row};
use crate::style::StyleSystem;
use crate::style::decl::Direction;
use crate::style::variant::NodeContext;

const FIXTURE: &str = include_str!("../../../../../../fixtures/classname/tailwind-merge.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    input: String,
    /// Output of plain `twMerge`.
    merged: String,
    /// Output of `twMerge` extended with RentnerPDF's config and the app's
    /// custom text sizes.
    merged_with_config: String,
    #[serde(default)]
    needs_theme_config: bool,
}

fn contexts() -> Vec<NodeContext> {
    let mut contexts = vec![NodeContext::default()];
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (index, count) in [(0, 1), (0, 3), (1, 3), (2, 3)] {
            contexts.push(NodeContext::new(index, count, direction));
        }
    }
    contexts.push(row(1, 2));
    contexts
}

fn same_everywhere(system: &StyleSystem, left: &str, right: &str) -> bool {
    let left = system.class_list(left);
    let right = system.class_list(right);
    contexts()
        .iter()
        .all(|context| left.compute(context, &[]) == right.compute(context, &[]))
}

#[test]
fn twmerge_output_computes_identically() {
    let fixture: Fixture = serde_json::from_str(FIXTURE).expect("valid fixture");
    assert!(fixture.cases.len() >= 50, "{} cases", fixture.cases.len());
    let system = app_system();
    for case in &fixture.cases {
        let issues = system.class_list(&case.input).issues().to_vec();
        assert!(issues.is_empty(), "{}: {issues:?}", case.name);
        assert!(
            same_everywhere(&system, &case.input, &case.merged_with_config),
            "{}: `{}` vs configured twMerge `{}`",
            case.name,
            case.input,
            case.merged_with_config
        );
        // Without the configured twMerge, tailwind-merge drops `text-title` as a
        // color (its documented behavior for custom text sizes) and, until its
        // next major version, a `leading-*` before a font size.
        assert_eq!(
            same_everywhere(&system, &case.input, &case.merged),
            !case.needs_theme_config,
            "{}: `{}` vs twMerge `{}`",
            case.name,
            case.input,
            case.merged
        );
    }
}
