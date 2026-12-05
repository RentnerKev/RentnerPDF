//! Document-local options for automatic hyphenation.

use serde::Deserialize;

/// Controls automatic hyphenation in languages with an embedded dictionary.
/// An explicit soft hyphen in document text retains its usual behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hyphenation {
    /// Minimum length of a word before it can be hyphenated, from 0 to 256.
    /// Omit for the engine's default.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_word: Option<u16>,
    /// Minimum length before a hyphen, from 0 to 256. Omit for the language's default.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_before: Option<u16>,
    /// Minimum length after a hyphen, from 0 to 256. Defaults to an explicit
    /// minimum before the hyphen or the language's default.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_after: Option<u16>,
    /// Whole Latin words, matched without regard to case while preserving
    /// their accent spelling. U+00AD marks eligible breaks. An entry without
    /// U+00AD suppresses automatic breaks in that word.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<String>>", optional))]
    pub exceptions: Vec<String>,
}
