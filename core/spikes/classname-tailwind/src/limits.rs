//! Input limits for untrusted class strings and theme CSS (docs/planning/07-security.md).

/// Limits applied by the class parser and the `@theme` reader. Exceeding a
/// limit never panics: the input is truncated or skipped with a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of one `className` string.
    pub max_class_list_bytes: usize,
    /// Classes in one `className` string.
    pub max_classes: usize,
    /// Bytes of one class token.
    pub max_class_bytes: usize,
    /// Variants on one class (`odd:print:…`).
    pub max_variants: usize,
    /// Grid tracks after `repeat()` expansion.
    pub max_grid_tracks: usize,
    /// Bytes of theme CSS.
    pub max_css_bytes: usize,
    /// Custom-property declarations read from theme CSS.
    pub max_css_declarations: usize,
    /// Nesting of `@layer`/`@media` blocks the reader descends into.
    pub max_css_nesting: usize,
    /// Depth of `var()` reference chains.
    pub max_var_depth: usize,
    /// Distinct class strings kept in an engine's cache.
    pub max_cached_class_lists: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_class_list_bytes: 16 * 1024,
            max_classes: 512,
            max_class_bytes: 512,
            max_variants: 8,
            max_grid_tracks: 1_000,
            max_css_bytes: 4 * 1024 * 1024,
            max_css_declarations: 50_000,
            max_css_nesting: 16,
            max_var_depth: 32,
            max_cached_class_lists: 65_536,
        }
    }
}
