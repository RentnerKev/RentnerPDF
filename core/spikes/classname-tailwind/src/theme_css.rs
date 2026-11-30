//! Minimal reader for Tailwind v4 theme CSS: `@theme` blocks, custom properties
//! on `:root`/`html`/`:host` and configured scope selectors, `initial` resets and
//! `@import` statements. Everything else is skipped. It never fetches anything.

use crate::limits::Limits;

/// Options for [`read_theme_css`].
#[derive(Debug, Clone, Default)]
pub struct ThemeCssOptions {
    /// Extra selectors (for example `.rentner-pdf`) whose custom properties
    /// override `:root` tokens. They let an app keep dark web tokens on `:root`
    /// and paper tokens for PDFs in one stylesheet.
    pub scopes: Vec<String>,
    pub limits: Limits,
}

/// One `@theme` operation, applied in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeOp {
    /// `--name: value`.
    Set { name: String, value: String },
    /// `--name: initial` removes one variable.
    Remove { name: String },
    /// `--color-*: initial` removes a namespace; `--*: initial` (empty prefix) removes all.
    ResetNamespace { prefix: String },
}

/// Diagnostics from reading theme CSS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CssWarning {
    UnterminatedComment,
    UnterminatedBlock,
    InputTooLarge {
        bytes: usize,
        limit: usize,
    },
    TooManyDeclarations {
        limit: usize,
    },
    NestingTooDeep {
        limit: usize,
    },
    /// A property in `@theme` that is not a custom property.
    IgnoredDeclaration {
        name: String,
    },
}

/// Raw result of reading theme CSS; [`crate::Theme::extend_with_css`] applies it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeCss {
    pub theme_ops: Vec<ThemeOp>,
    /// Custom properties from `:root`, `html`, `:host`, then scope selectors.
    pub tokens: Vec<(String, String)>,
    /// `@import` targets, recorded but never followed (`themeFromCssFile()` follows relative ones).
    pub imports: Vec<String>,
    pub warnings: Vec<CssWarning>,
}

/// Reads theme-relevant parts of a stylesheet.
#[must_use]
pub fn read_theme_css(css: &str, options: &ThemeCssOptions) -> ThemeCss {
    let mut output = ThemeCss::default();
    let limit = options.limits.max_css_bytes;
    let css = if css.len() > limit {
        output.warnings.push(CssWarning::InputTooLarge {
            bytes: css.len(),
            limit,
        });
        // Cut at a char boundary below the limit.
        let mut end = limit;
        while !css.is_char_boundary(end) {
            end -= 1;
        }
        css.get(..end).unwrap_or_default()
    } else {
        css
    };
    let mut reader = Reader {
        text: css,
        position: 0,
        options,
        output: &mut output,
        root_tokens: Vec::new(),
        scope_tokens: Vec::new(),
        declarations: 0,
    };
    reader.stylesheet(0);
    let Reader {
        mut root_tokens,
        scope_tokens,
        ..
    } = reader;
    root_tokens.extend(scope_tokens);
    output.tokens = root_tokens;
    output
}

struct Reader<'a, 'o> {
    text: &'a str,
    position: usize,
    options: &'o ThemeCssOptions,
    output: &'o mut ThemeCss,
    root_tokens: Vec<(String, String)>,
    scope_tokens: Vec<(String, String)>,
    declarations: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Theme,
    RootTokens,
    ScopeTokens,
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
            if trimmed.starts_with("/*") {
                match trimmed.get(2..).and_then(|after| after.find("*/")) {
                    Some(end) => self.position += end + 4,
                    None => {
                        self.output.warnings.push(CssWarning::UnterminatedComment);
                        self.position = self.text.len();
                    }
                }
            } else {
                return;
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
        self.position = self.position.min(self.text.len());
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
                    self.output.warnings.push(CssWarning::UnterminatedBlock);
                    return;
                }
            }
            self.position += 1;
        }
    }

    fn stylesheet(&mut self, nesting: usize) {
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return,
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
            Some(b';') => {
                self.position += 1;
                if name == "import"
                    && let Some(target) = import_target(prelude)
                {
                    self.output.imports.push(target);
                }
            }
            Some(b'{') => match name.as_str() {
                "theme" => {
                    self.position += 1;
                    self.declarations(BlockKind::Theme);
                }
                // Tailwind projects put `:root` tokens into `@layer base { … }`.
                "layer" | "media" if nesting < self.options.limits.max_css_nesting => {
                    let applies = name == "layer" || prelude.to_ascii_lowercase().contains("print");
                    if applies {
                        self.position += 1;
                        self.stylesheet(nesting + 1);
                    } else {
                        self.skip_block();
                    }
                }
                "layer" | "media" => {
                    self.output.warnings.push(CssWarning::NestingTooDeep {
                        limit: self.options.limits.max_css_nesting,
                    });
                    self.skip_block();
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
        let selectors: Vec<String> = prelude
            .split(',')
            .map(|selector| selector.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        let is_root = selectors.iter().any(|selector| {
            matches!(
                selector.to_ascii_lowercase().as_str(),
                ":root" | "html" | ":host"
            )
        });
        let is_scope = selectors.iter().any(|selector| {
            self.options
                .scopes
                .iter()
                .any(|scope| scope.trim() == selector)
        });
        let kind = match (is_scope, is_root) {
            (true, _) => BlockKind::ScopeTokens,
            (false, true) => BlockKind::RootTokens,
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
                    self.output.warnings.push(CssWarning::UnterminatedBlock);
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
        let name = self.read_until(b":;{}").trim();
        match self.peek() {
            Some(b':') => self.position += 1,
            Some(b'{') => {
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
        if !name.starts_with("--") {
            if kind == BlockKind::Theme {
                self.output.warnings.push(CssWarning::IgnoredDeclaration {
                    name: name.to_owned(),
                });
            }
            return;
        }
        self.declarations += 1;
        if self.declarations > self.options.limits.max_css_declarations {
            if self.declarations == self.options.limits.max_css_declarations + 1 {
                self.output.warnings.push(CssWarning::TooManyDeclarations {
                    limit: self.options.limits.max_css_declarations,
                });
            }
            return;
        }
        let value = value
            .strip_suffix("!important")
            .map_or(value, str::trim_end)
            .to_owned();
        let name = name.to_owned();
        match kind {
            BlockKind::Theme => self.output.theme_ops.push(theme_op(name, value)),
            BlockKind::RootTokens => self.root_tokens.push((name, value)),
            BlockKind::ScopeTokens => self.scope_tokens.push((name, value)),
        }
    }
}

fn theme_op(name: String, value: String) -> ThemeOp {
    if !value.eq_ignore_ascii_case("initial") {
        return ThemeOp::Set { name, value };
    }
    match name.strip_suffix('*') {
        Some(prefix) => ThemeOp::ResetNamespace {
            prefix: prefix.to_owned(),
        },
        None => ThemeOp::Remove { name },
    }
}

fn import_target(prelude: &str) -> Option<String> {
    let prelude = prelude.trim();
    let quoted = |text: &str| -> Option<String> {
        let quote = text
            .chars()
            .next()
            .filter(|character| matches!(character, '"' | '\''))?;
        let inner = text.get(1..)?;
        inner
            .find(quote)
            .and_then(|end| inner.get(..end))
            .map(str::to_owned)
    };
    if let Some(url) = prelude.strip_prefix("url(") {
        let inner = url.split(')').next()?.trim();
        return quoted(inner).or_else(|| Some(inner.to_owned()));
    }
    quoted(prelude)
}
