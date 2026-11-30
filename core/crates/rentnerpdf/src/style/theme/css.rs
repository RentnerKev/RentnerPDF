//! Minimal reader for the embedded theme CSS: custom properties in `@theme`
//! blocks (any options) and in `:root` rules. Everything else, including
//! nested at-rules such as `@keyframes` and `@utility` blocks, is skipped.
//! App stylesheets (`themeFromCss()`, Phase 3) extend this reader with
//! `@import`, scope selectors, `initial` resets and input limits.

/// A problem in theme CSS; the embedded files have none (tested).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CssIssue {
    UnterminatedComment,
    UnterminatedBlock,
    /// A property in `@theme` that is not a custom property.
    IgnoredDeclaration {
        name: String,
    },
}

/// Custom properties in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ThemeCss {
    /// Declarations from `@theme` blocks.
    pub(crate) theme: Vec<(String, String)>,
    /// Declarations from `:root`, `html` and `:host` rules.
    pub(crate) tokens: Vec<(String, String)>,
    pub(crate) issues: Vec<CssIssue>,
}

pub(crate) fn read_theme_css(css: &str) -> ThemeCss {
    let mut reader = Reader {
        text: css,
        position: 0,
        output: ThemeCss::default(),
    };
    reader.stylesheet();
    reader.output
}

struct Reader<'a> {
    text: &'a str,
    position: usize,
    output: ThemeCss,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Theme,
    Root,
}

impl<'a> Reader<'a> {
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
                    self.output.issues.push(CssIssue::UnterminatedBlock);
                    return;
                }
            }
            self.position += 1;
        }
    }

    fn stylesheet(&mut self) {
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return,
                Some(b'}' | b';') => self.position += 1,
                Some(b'@') => self.at_rule(),
                Some(_) => self.qualified_rule(),
            }
        }
    }

    fn at_rule(&mut self) {
        self.position += 1;
        let name_len = self
            .rest()
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '-'))
            .unwrap_or(self.rest().len());
        let is_theme = self
            .rest()
            .get(..name_len)
            .is_some_and(|name| name.eq_ignore_ascii_case("theme"));
        self.position += name_len;
        self.read_until(b"{;}");
        match self.peek() {
            Some(b';') => self.position += 1,
            Some(b'{') if is_theme => {
                self.position += 1;
                self.declarations(BlockKind::Theme);
            }
            Some(b'{') => self.skip_block(),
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
        let is_root = prelude.split(',').any(|selector| {
            matches!(
                selector.trim().to_ascii_lowercase().as_str(),
                ":root" | "html" | ":host"
            )
        });
        if is_root {
            self.position += 1;
            self.declarations(BlockKind::Root);
        } else {
            self.skip_block();
        }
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
                self.output.issues.push(CssIssue::IgnoredDeclaration {
                    name: name.to_owned(),
                });
            }
            return;
        }
        let entry = (name.to_owned(), value.to_owned());
        match kind {
            BlockKind::Theme => self.output.theme.push(entry),
            BlockKind::Root => self.output.tokens.push(entry),
        }
    }
}
