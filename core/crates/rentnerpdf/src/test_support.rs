//! Shared setup for the colocated unit tests: font registries read from the
//! repository's font files and the property-test configuration.
#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use std::path::{Path, PathBuf};

use proptest::test_runner::Config;

use crate::text::{FontOrigin, FontRegistry};

/// Noto Sans regular and bold from the npm package's bundled fonts.
pub(crate) const NOTO_SANS_REGULAR_BOLD: [&str; 2] = [
    "web/src/fonts/NotoSans-Regular.ttf",
    "web/src/fonts/NotoSans-Bold.ttf",
];

/// The fonts at `paths` (relative to the repository root), registered in
/// order as user fonts.
pub(crate) fn font_registry(paths: impl IntoIterator<Item = impl AsRef<Path>>) -> FontRegistry {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut fonts = FontRegistry::default();
    for path in paths {
        let data = std::fs::read(root.join(path)).expect("font file");
        fonts.register(data, FontOrigin::User).expect("valid font");
    }
    fonts
}

/// `default_cases` cases per property, or `PROPTEST_CASES`.
pub(crate) fn proptest_config(default_cases: u32) -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(default_cases);
    Config {
        cases,
        ..Config::default()
    }
}
