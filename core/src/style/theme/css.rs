//! Reader for theme CSS (D-22): custom properties in `@theme` blocks (with
//! their options), on `:root`, `html` and `:host` and on configured scope
//! selectors, `initial` resets, and the rules inside `@layer` blocks and
//! `@media` blocks that apply to print. Everything else, including
//! `@import` (never followed here), `@utility`, `@keyframes` and ordinary
//! style rules, is skipped. Garbage input produces issues, never panics.

use crate::style::values::truncated;

/// Bytes of one stylesheet; the rest is ignored with an issue.
pub(crate) const MAX_CSS_BYTES: usize = 4 * 1024 * 1024;
/// Custom-property declarations read from one stylesheet.
pub(crate) const MAX_DECLARATIONS: usize = 50_000;
/// Nesting of `@layer`/`@media` blocks the reader descends into.
pub(crate) const MAX_NESTING: usize = 16;

/// A problem in theme CSS; the embedded files have none (tested).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CssIssue {
    UnterminatedComment,
    UnterminatedBlock,
    /// The stylesheet is larger than [`MAX_CSS_BYTES`]; the rest is ignored.
    TooLarge {
        bytes: usize,
    },
    /// An individual CSS property or value exceeds the value byte limit.
    ValueTooLarge {
        name: String,
    },
    /// More than [`MAX_DECLARATIONS`] custom properties; the rest is ignored.
    TooManyDeclarations,
    /// `@layer`/`@media` blocks nested deeper than [`MAX_NESTING`].
    NestingTooDeep,
    /// `@theme` inside another block; Tailwind only allows it at the top level.
    NestedTheme,
    /// A property in `@theme` that is not a custom property, or a malformed name.
    IgnoredDeclaration {
        name: String,
    },
    /// A namespace reset such as `--color-*` with a value other than `initial`.
    InvalidReset {
        name: String,
    },
}

/// One `@theme` declaration, applied in source order like Tailwind does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ThemeOp {
    /// `--name: value`. A `default` declaration (`@theme default`) never
    /// replaces a variable that a non-default declaration set.
    Set {
        name: String,
        value: String,
        default: bool,
    },
    /// `--name: initial` removes one variable.
    Remove { name: String, default: bool },
    /// `--color-*: initial` removes a namespace (`--color`); `--*: initial`
    /// (`None`) removes every theme variable.
    Reset { namespace: Option<String> },
}

/// What a stylesheet contributes to a theme, in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ThemeCss {
    /// Declarations from `@theme` blocks.
    pub(crate) theme: Vec<ThemeOp>,
    /// Custom properties from `:root`, `html` and `:host` rules.
    pub(crate) root: Vec<(String, String)>,
    /// Custom properties from rules for one of the scope selectors.
    pub(crate) scope: Vec<(String, String)>,
    pub(crate) issues: Vec<CssIssue>,
}

/// Reads the theme-relevant parts of a stylesheet. `scopes` are selectors
/// such as `.rentner-pdf` whose custom properties override `:root` ones.
pub(crate) fn read_theme_css(css: &str, scopes: &[&str]) -> ThemeCss {
    let mut output = ThemeCss::default();
    let css = if css.len() > MAX_CSS_BYTES {
        output.issues.push(CssIssue::TooLarge { bytes: css.len() });
        css.get(..css.floor_char_boundary(MAX_CSS_BYTES))
            .unwrap_or_default()
    } else {
        css
    };
    let scopes: Vec<String> = scopes.iter().map(|scope| normalize(scope)).collect();
    let mut reader = Reader {
        text: css,
        position: 0,
        scopes: &scopes,
        output,
        declarations: 0,
    };
    reader.stylesheet(0);
    reader.output
}

/// A selector with collapsed whitespace, for comparisons.
fn normalize(selector: &str) -> String {
    selector.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Reader<'a, 's> {
    text: &'a str,
    position: usize,
    scopes: &'s [String],
    output: ThemeCss,
    declarations: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Theme { default: bool },
    Root,
    Scope,
}

impl<'a> Reader<'a, '_> {
    fn rest(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn skip_trivia(&mut self) {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            self.position += rest.len() - trimmed.len();
            if !trimmed.starts_with("/*") {
                return;
            }
            match trimmed.get(2..).and_then(|after| after.find("*/")) {
                Some(end) => self.position += end + 4,
                None => {
                    self.output.issues.push(CssIssue::UnterminatedComment);
                    self.position = self.text.len();
                }
            }
        }
    }

    /// Reads up to (not including) one of `stops` at nesting depth 0,
    /// skipping strings, comments and balanced `()`/`[]`.
    fn read_until(&mut self, stops: &[u8]) -> &'a str {
        let start = self.position;
        let bytes = self.text.as_bytes();
        let mut depth = 0usize;
        while let Some(&byte) = bytes.get(self.position) {
            match byte {
                b'"' | b'\'' => {
                    self.position += 1;
                    while let Some(&inner) = bytes.get(self.position) {
                        self.position += 1;
                        if inner == b'\\' {
                            self.position += 1;
                        } else if inner == byte {
                            break;
                        }
                    }
                    continue;
                }
                b'/' if bytes.get(self.position + 1) == Some(&b'*') => {
                    match self.rest().get(2..).and_then(|after| after.find("*/")) {
                        Some(end) => self.position += end + 4,
                        None => self.position = self.text.len(),
                    }
                    continue;
                }
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth = depth.saturating_sub(1),
                _ if depth == 0 && stops.contains(&byte) => break,
                _ => {}
            }
            self.position += 1;
        }
        // An escape at the very end can leave the position inside a character
        // or past the end.
        self.position = self.text.ceil_char_boundary(self.position);
        self.text.get(start..self.position).unwrap_or_default()
    }

    /// Skips a `{ … }` block; the opening brace is the current byte.
    fn skip_block(&mut self) {
        self.position += 1;
        let mut depth = 1usize;
        while depth > 0 {
            self.read_until(b"{}");
            match self.peek() {
                Some(b'{') => depth += 1,
                Some(b'}') => depth -= 1,
                _ => {
                    self.output.issues.push(CssIssue::UnterminatedBlock);
                    return;
                }
            }
            self.position += 1;
        }
    }

    /// Rules until the end of input (`nesting` 0) or the closing brace of
    /// the enclosing `@layer`/`@media` block.
    fn stylesheet(&mut self, nesting: usize) {
        loop {
            self.skip_trivia();
            match self.peek() {
                None => {
                    if nesting > 0 {
                        self.output.issues.push(CssIssue::UnterminatedBlock);
                    }
                    return;
                }
                Some(b'}') if nesting > 0 => {
                    self.position += 1;
                    return;
                }
                Some(b'}' | b';') => self.position += 1,
                Some(b'@') => self.at_rule(nesting),
                Some(_) => self.qualified_rule(),
            }
        }
    }

    fn at_rule(&mut self, nesting: usize) {
        self.position += 1;
        let name_len = self
            .rest()
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '-'))
            .unwrap_or(self.rest().len());
        let name = self
            .rest()
            .get(..name_len)
            .unwrap_or_default()
            .to_ascii_lowercase();
        self.position += name_len;
        let prelude = self.read_until(b"{;}");
        match self.peek() {
            Some(b';') => self.position += 1,
            Some(b'{') => match name.as_str() {
                "theme" if nesting == 0 => {
                    let default = prelude
                        .split_whitespace()
                        .any(|option| option.eq_ignore_ascii_case("default"));
                    self.position += 1;
                    self.declarations(BlockKind::Theme { default });
                }
                "theme" => {
                    self.output.issues.push(CssIssue::NestedTheme);
                    self.skip_block();
                }
                // Tailwind projects put `:root` tokens into `@layer base { … }`.
                "layer" | "media" if name == "layer" || applies_to_print(prelude) => {
                    if nesting < MAX_NESTING {
                        self.position += 1;
                        self.stylesheet(nesting + 1);
                    } else {
                        self.output.issues.push(CssIssue::NestingTooDeep);
                        self.skip_block();
                    }
                }
                _ => self.skip_block(),
            },
            _ => {}
        }
    }

    fn qualified_rule(&mut self) {
        let prelude = self.read_until(b"{;}");
        match self.peek() {
            Some(b'{') => {}
            Some(_) => {
                self.position += 1;
                return;
            }
            None => return,
        }
        let selectors: Vec<String> = prelude.split(',').map(normalize).collect();
        let is_scope = selectors
            .iter()
            .any(|selector| self.scopes.contains(selector));
        let is_root = selectors.iter().any(|selector| {
            matches!(
                selector.to_ascii_lowercase().as_str(),
                ":root" | "html" | ":host"
            )
        });
        let kind = match (is_scope, is_root) {
            (true, _) => BlockKind::Scope,
            (false, true) => BlockKind::Root,
            (false, false) => {
                self.skip_block();
                return;
            }
        };
        self.position += 1;
        self.declarations(kind);
    }

    fn declarations(&mut self, kind: BlockKind) {
        loop {
            self.skip_trivia();
            match self.peek() {
                None => {
                    self.output.issues.push(CssIssue::UnterminatedBlock);
                    return;
                }
                Some(b'}') => {
                    self.position += 1;
                    return;
                }
                Some(b';') => self.position += 1,
                Some(b'@') => {
                    // Nested at-rules such as `@keyframes` inside `@theme`.
                    self.read_until(b"{;}");
                    match self.peek() {
                        Some(b'{') => self.skip_block(),
                        Some(b';') => self.position += 1,
                        _ => {}
                    }
                }
                Some(_) => self.declaration(kind),
            }
        }
    }

    fn declaration(&mut self, kind: BlockKind) {
        // Like CSS Nesting: anything but a custom property that reaches a
        // `{` before its end is a nested rule, also with a `:` in its
        // selector (`&:where(.print) { … }`).
        if !self.rest().starts_with("--") {
            let start = self.position;
            self.read_until(b";{}");
            if self.peek() == Some(b'{') {
                self.skip_block();
                return;
            }
            self.position = start;
        }
        let name = self.read_until(b":;{}").trim();
        match self.peek() {
            Some(b':') => self.position += 1,
            Some(b'{') => {
                // A nested rule whose selector starts with `--`.
                self.skip_block();
                return;
            }
            Some(b';') => {
                self.position += 1;
                return;
            }
            _ => return,
        }
        let value = self.read_until(b";}").trim();
        if self.peek() == Some(b';') {
            self.position += 1;
        }
        if !is_custom_property(name) {
            if matches!(kind, BlockKind::Theme { .. }) {
                self.output.issues.push(CssIssue::IgnoredDeclaration {
                    name: truncated(name),
                });
            }
            return;
        }
        self.declarations += 1;
        if self.declarations > MAX_DECLARATIONS {
            if self.declarations == MAX_DECLARATIONS + 1 {
                self.output.issues.push(CssIssue::TooManyDeclarations);
            }
            return;
        }
        if value.len() > super::MAX_VALUE_BYTES || name.len() > super::MAX_VALUE_BYTES {
            self.output.issues.push(CssIssue::ValueTooLarge {
                name: truncated(name),
            });
            return;
        }
        let value = value
            .strip_suffix("!important")
            .map_or(value, str::trim_end)
            .to_owned();
        let name = name.to_owned();
        match kind {
            BlockKind::Theme { default } => {
                if let Some(op) = self.theme_op(name, value, default) {
                    self.output.theme.push(op);
                }
            }
            BlockKind::Root | BlockKind::Scope if name.ends_with("-*") || name == "--*" => {
                self.output
                    .issues
                    .push(CssIssue::IgnoredDeclaration { name });
            }
            BlockKind::Root => self.output.root.push((name, value)),
            BlockKind::Scope => self.output.scope.push((name, value)),
        }
    }

    fn theme_op(&mut self, name: String, value: String, default: bool) -> Option<ThemeOp> {
        let initial = value.eq_ignore_ascii_case("initial");
        // Like Tailwind: `--*` and `--namespace-*` are resets, nothing else.
        let namespace = match name.as_str() {
            "--*" => Some(None),
            _ => name
                .strip_suffix("-*")
                .map(|namespace| Some(namespace.to_owned())),
        };
        match namespace {
            Some(namespace) if initial => Some(ThemeOp::Reset { namespace }),
            Some(_) => {
                self.output.issues.push(CssIssue::InvalidReset { name });
                None
            }
            None if initial => Some(ThemeOp::Remove { name, default }),
            None => Some(ThemeOp::Set {
                name,
                value,
                default,
            }),
        }
    }
}

/// `--name` with name characters only, or a namespace reset such as
/// `--color-*` or `--*`.
pub(crate) fn is_custom_property(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("--") else {
        return false;
    };
    if rest == "*" {
        return true;
    }
    let rest = rest.strip_suffix("-*").unwrap_or(rest);
    // Escapes such as `--spacing-1\.5` are kept as written.
    !rest.is_empty()
        && rest.chars().all(|character| {
            character.is_alphanumeric() || matches!(character, '-' | '_' | '\\' | '.' | '/')
        })
}

/// Whether a `@media` prelude matches paper: a query list containing
/// `print` or `all` without further conditions.
fn applies_to_print(prelude: &str) -> bool {
    prelude.split(',').any(|query| {
        let query = query.trim().to_ascii_lowercase();
        let query = query.strip_prefix("only ").unwrap_or(&query).trim();
        matches!(query, "print" | "all")
    })
}
