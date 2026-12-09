//! Small CSS value helpers: top-level splitting, `var()` substitution and a
//! linear `calc()` evaluator. No general CSS engine.

use std::borrow::Cow;
use std::collections::HashMap;

use super::units::{
    Dimension, Length, Unit, UnitContext, parse_dimension, parse_unit, split_number,
};

/// Maximum nesting of parentheses inside one value.
const MAX_VALUE_DEPTH: usize = 16;

/// A numeric CSS value: a plain number or a (linear) length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Quantity {
    Number(f32),
    Length(Length),
}

/// Splits `text` at `separator` outside of `()`, `[]` and quotes.
pub(crate) fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    split_top_level_with(text, separator, CssValueSyntax::Tailwind).collect()
}

#[derive(Clone, Copy)]
pub(crate) enum CssValueSyntax {
    /// Square brackets group arbitrary values.
    Tailwind,
    /// Backslashes escape characters inside quoted strings.
    Svg,
}

/// Splits at a separator outside quotes and grouped values.
pub(crate) fn split_top_level_with(
    text: &str,
    separator: char,
    syntax: CssValueSyntax,
) -> impl Iterator<Item = &str> {
    let (mut depth, mut quote, mut escaped) = (0_usize, None, false);
    let max_depth = match syntax {
        CssValueSyntax::Tailwind => usize::MAX,
        CssValueSyntax::Svg => u32::MAX as usize,
    };
    text.split(move |character| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        match (quote, character) {
            (Some(_), '\\') if matches!(syntax, CssValueSyntax::Svg) => escaped = true,
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(') => depth = depth.saturating_add(1).min(max_depth),
            (None, ')') => depth = depth.saturating_sub(1),
            (None, '[') if matches!(syntax, CssValueSyntax::Tailwind) => depth += 1,
            (None, ']') if matches!(syntax, CssValueSyntax::Tailwind) => {
                depth = depth.saturating_sub(1);
            }
            (None, _) if depth == 0 && character == separator => return true,
            _ => {}
        }
        false
    })
}

/// Trims each font family and drops empty entries.
pub(crate) fn font_families<'a>(
    fields: impl Iterator<Item = &'a str>,
) -> impl Iterator<Item = &'a str> {
    fields
        .map(|family| family.trim().trim_matches(['"', '\'']).trim())
        .filter(|family| !family.is_empty())
}

/// Splits at whitespace outside of `()`, `[]` and quotes; drops empty parts.
pub(crate) fn split_whitespace_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start: Option<usize> = None;
    for (index, character) in text.char_indices() {
        let separator = quote.is_none() && depth == 0 && character.is_whitespace();
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            _ => {}
        }
        match (separator, start) {
            (true, Some(begin)) => {
                if let Some(part) = text.get(begin..index) {
                    parts.push(part);
                }
                start = None;
            }
            (false, None) => start = Some(index),
            _ => {}
        }
    }
    if let Some(part) = start.and_then(|begin| text.get(begin..)) {
        parts.push(part);
    }
    parts
}

/// Returns the content of `name(...)` when `text` is exactly one such call.
pub(crate) fn function_arguments<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let text = text.trim();
    let prefix_end = name.len();
    let (prefix, rest) = text.split_at_checked(prefix_end)?;
    if !prefix.eq_ignore_ascii_case(name) {
        return None;
    }
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    // Reject `f(a) g(b)`: the first `(` must close at the very end.
    let mut depth = 1usize;
    for character in inner.chars() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(inner)
}

/// Error from `var()` substitution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VarError {
    /// A referenced variable is undefined and has no fallback.
    Undefined(String),
    /// Reference chain is cyclic or deeper than the limit.
    TooDeep,
    /// An input, expanded value or substitution chain exceeds its work budget.
    Budget,
    /// Unbalanced parentheses.
    Malformed,
}

/// Maximum bytes read or produced for a single CSS value.
pub(crate) const MAX_VALUE_BYTES: usize = 16 * 1024;
const MAX_VAR_STEPS: usize = 1024;

/// Successful values retain the depth and work their reference chains require
/// so memoization cannot make a limit depend on declaration order.
#[derive(Default)]
pub(crate) struct VarCache {
    values: HashMap<Box<str>, (Box<str>, usize, usize)>,
    bytes: usize,
}

impl VarCache {
    pub(crate) fn resolve<'a>(
        &mut self,
        name: &str,
        raw: &str,
        lookup: &dyn Fn(&str) -> Option<&'a str>,
        depth: usize,
    ) -> Result<(), VarError> {
        if self.values.contains_key(name) {
            return Ok(());
        }
        let mut resolver = Substitution {
            lookup,
            cache: Some(self),
            steps: MAX_VAR_STEPS,
            stack: Vec::new(),
        };
        resolver.variable(name, raw, depth, &mut String::new())?;
        Ok(())
    }

    pub(crate) fn into_values(self) -> HashMap<Box<str>, Box<str>> {
        self.values
            .into_iter()
            .map(|(name, (value, _, _))| (name, value))
            .collect()
    }
}

/// Resolves one value, optionally retaining successful variables for theme construction.
pub(crate) fn substitute_vars<'a, 'b, 'text>(
    text: &'text str,
    lookup: &'b dyn Fn(&str) -> Option<&'a str>,
    max_depth: usize,
    cache: Option<&'b mut VarCache>,
) -> Result<Cow<'text, str>, VarError> {
    if text.len() > MAX_VALUE_BYTES {
        return Err(VarError::Budget);
    }
    if find_var_call(text).is_none() {
        return Ok(Cow::Borrowed(text));
    }
    let mut output = String::new();
    let mut resolver = Substitution {
        lookup,
        cache,
        steps: MAX_VAR_STEPS,
        stack: Vec::new(),
    };
    resolver.expand(text, max_depth, &mut output)?;
    Ok(Cow::Owned(output))
}

struct Substitution<'a, 'b> {
    lookup: &'b dyn Fn(&str) -> Option<&'a str>,
    cache: Option<&'b mut VarCache>,
    steps: usize,
    stack: Vec<String>,
}

fn append_value(output: &mut String, text: &str) -> Result<(), VarError> {
    if text.len() > MAX_VALUE_BYTES - output.len() {
        return Err(VarError::Budget);
    }
    output.push_str(text);
    Ok(())
}

impl Substitution<'_, '_> {
    fn expand(&mut self, text: &str, depth: usize, output: &mut String) -> Result<usize, VarError> {
        if text.len() > MAX_VALUE_BYTES {
            return Err(VarError::Budget);
        }
        let mut used_depth = 0;
        let mut rest = text;
        while let Some((before, name_len)) = find_var_call(rest) {
            self.steps = self.steps.checked_sub(1).ok_or(VarError::Budget)?;
            append_value(output, before.0)?;
            let after_name = rest.get(before.1 + name_len..).ok_or(VarError::Malformed)?;
            let close = matching_paren(after_name).ok_or(VarError::Malformed)?;
            let arguments = after_name.get(..close).ok_or(VarError::Malformed)?;
            let (name, fallback) = match arguments.split_once(',') {
                Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
                None => (arguments.trim(), None),
            };
            let nested = match (self.lookup)(name) {
                Some(raw) if raw.trim() != "initial" => {
                    let depth = depth.checked_sub(1).ok_or(VarError::TooDeep)?;
                    self.variable(name, raw, depth, output)?
                }
                _ => {
                    let fallback = fallback.ok_or_else(|| VarError::Undefined(name.to_owned()))?;
                    self.expand(
                        fallback,
                        depth.checked_sub(1).ok_or(VarError::TooDeep)?,
                        output,
                    )?
                }
            };
            used_depth = used_depth.max(1 + nested);
            rest = after_name.get(close + 1..).ok_or(VarError::Malformed)?;
        }
        append_value(output, rest)?;
        Ok(used_depth)
    }

    fn variable(
        &mut self,
        name: &str,
        raw: &str,
        depth: usize,
        output: &mut String,
    ) -> Result<usize, VarError> {
        if let Some((value, nested, steps)) =
            self.cache.as_ref().and_then(|cache| cache.values.get(name))
        {
            if *nested > depth {
                return Err(VarError::TooDeep);
            }
            self.steps = self.steps.checked_sub(*steps).ok_or(VarError::Budget)?;
            append_value(output, value)?;
            return Ok(*nested);
        }
        if self.stack.iter().any(|entry| entry == name) {
            return Err(VarError::TooDeep);
        }
        let start = output.len();
        let steps = self.steps;
        self.stack.push(name.to_owned());
        let nested = self.expand(raw, depth, output);
        self.stack.pop();
        let nested = nested?;
        if let Some(cache) = &mut self.cache {
            let resolved = &output[start..];
            let cost = name.len() + resolved.len() + 64;
            const MAX_THEME_BYTES: usize = 16 * 1024 * 1024;
            if cost > MAX_THEME_BYTES - cache.bytes {
                return Err(VarError::Budget);
            }
            cache.bytes += cost;
            cache
                .values
                .insert(name.into(), (resolved.into(), nested, steps - self.steps));
        }
        Ok(nested)
    }
}

/// Finds the next `var(` or `--theme(` call; returns the text before it, its
/// byte offset and the length of the function name including `(`.
fn find_var_call(text: &str) -> Option<((&str, usize), usize)> {
    let var_index = text.find("var(").filter(|&index| {
        // `--theme(` must not match as `var(`; `--var(` is not a CSS function either.
        index == 0
            || !text
                .as_bytes()
                .get(index - 1)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    });
    let theme_index = text.find("--theme(");
    let (index, len) = match (var_index, theme_index) {
        (Some(var), Some(theme)) if theme < var => (theme, "--theme(".len()),
        (Some(var), _) => (var, "var(".len()),
        (None, Some(theme)) => (theme, "--theme(".len()),
        (None, None) => return None,
    };
    Some(((text.get(..index)?, index), len))
}

/// Index of the `)` closing an already opened parenthesis.
fn matching_paren(text: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Value(Quantity),
    Plus,
    Minus,
    Star,
    Slash,
    Comma,
    Open,
    Close,
    Function(&'a str),
}

/// Evaluates a number, dimension or `calc()`/`min()`/`max()`/`clamp()` expression.
/// Lengths stay linear (`pt + % + em`); `min`/`max`/`clamp` need absolute arguments.
pub(crate) fn eval_quantity(text: &str, units: &UnitContext) -> Option<Quantity> {
    let text = text.trim();
    if let Some(dimension) = parse_dimension(text) {
        return dimension_quantity(dimension, units);
    }
    let tokens = tokenize(text, units)?;
    let mut parser = ExpressionParser {
        tokens: &tokens,
        position: 0,
        depth: 0,
    };
    let value = parser.sum()?;
    (parser.position == tokens.len()).then_some(value)
}

fn dimension_quantity(dimension: Dimension, units: &UnitContext) -> Option<Quantity> {
    match dimension.unit {
        Unit::Number => Some(Quantity::Number(dimension.value)),
        Unit::Fr => None,
        _ => dimension.to_length(units).map(Quantity::Length),
    }
}

fn tokenize<'a>(text: &'a str, units: &UnitContext) -> Option<Vec<Token<'a>>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        let previous_is_value = matches!(tokens.last(), Some(Token::Value(_) | Token::Close));
        if character.is_whitespace() {
            rest = rest.trim_start();
            continue;
        }
        let starts_number = character.is_ascii_digit()
            || character == '.'
            || (matches!(character, '+' | '-')
                && !previous_is_value
                && rest
                    .get(1..)
                    .and_then(|after| after.chars().next())
                    .is_some_and(|next| next.is_ascii_digit() || next == '.'));
        if starts_number {
            let (value, after_number) = split_number(rest)?;
            let unit_len = after_number
                .find(|candidate: char| !(candidate.is_ascii_alphabetic() || candidate == '%'))
                .unwrap_or(after_number.len());
            let (unit_text, after_unit) = after_number.split_at_checked(unit_len)?;
            let unit = parse_unit(unit_text)?;
            let quantity = dimension_quantity(Dimension { value, unit }, units)?;
            tokens.push(Token::Value(quantity));
            rest = after_unit;
            continue;
        }
        if character.is_ascii_alphabetic() {
            let ident_len = rest
                .find(|candidate: char| !(candidate.is_ascii_alphanumeric() || candidate == '-'))
                .unwrap_or(rest.len());
            let (ident, after_ident) = rest.split_at_checked(ident_len)?;
            if let Some(after_paren) = after_ident.strip_prefix('(') {
                tokens.push(Token::Function(ident));
                rest = after_paren;
            } else {
                let value = match ident.to_ascii_lowercase().as_str() {
                    "infinity" => f32::INFINITY,
                    "pi" => std::f32::consts::PI,
                    "e" => std::f32::consts::E,
                    _ => return None,
                };
                tokens.push(Token::Value(Quantity::Number(value)));
                rest = after_ident;
            }
            continue;
        }
        let token = match character {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            ',' => Token::Comma,
            '(' => Token::Open,
            ')' => Token::Close,
            _ => return None,
        };
        tokens.push(token);
        rest = rest.get(character.len_utf8()..)?;
    }
    Some(tokens)
}

struct ExpressionParser<'t, 'a> {
    tokens: &'t [Token<'a>],
    position: usize,
    depth: usize,
}

impl<'a> ExpressionParser<'_, 'a> {
    fn peek(&self) -> Option<Token<'a>> {
        self.tokens.get(self.position).copied()
    }

    fn next(&mut self) -> Option<Token<'a>> {
        let token = self.peek();
        self.position += 1;
        token
    }

    fn sum(&mut self) -> Option<Quantity> {
        let mut value = self.product()?;
        while let Some(token @ (Token::Plus | Token::Minus)) = self.peek() {
            self.position += 1;
            let right = self.product()?;
            let right = if token == Token::Minus {
                negate(right)
            } else {
                right
            };
            value = match (value, right) {
                (Quantity::Number(left), Quantity::Number(right)) => Quantity::Number(left + right),
                (Quantity::Length(left), Quantity::Length(right)) => Quantity::Length(left + right),
                _ => return None,
            };
        }
        Some(value)
    }

    fn product(&mut self) -> Option<Quantity> {
        let mut value = self.unary()?;
        while let Some(token @ (Token::Star | Token::Slash)) = self.peek() {
            self.position += 1;
            let right = self.unary()?;
            value = match (token, value, right) {
                (Token::Star, Quantity::Number(left), Quantity::Number(right)) => {
                    Quantity::Number(left * right)
                }
                (Token::Star, Quantity::Length(length), Quantity::Number(factor))
                | (Token::Star, Quantity::Number(factor), Quantity::Length(length)) => {
                    Quantity::Length(scale_length(length, factor))
                }
                (Token::Slash, Quantity::Number(left), Quantity::Number(right)) if right != 0.0 => {
                    Quantity::Number(left / right)
                }
                (Token::Slash, Quantity::Length(length), Quantity::Number(divisor))
                    if divisor != 0.0 =>
                {
                    Quantity::Length(length.scale(1.0 / divisor))
                }
                _ => return None,
            };
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<Quantity> {
        let mut negative = false;
        while self.peek() == Some(Token::Minus) {
            self.position += 1;
            negative = !negative;
        }
        let value = self.primary()?;
        Some(if negative { negate(value) } else { value })
    }

    fn primary(&mut self) -> Option<Quantity> {
        match self.next()? {
            Token::Value(value) => Some(value),
            Token::Open => self.nested(|parser| parser.sum()),
            Token::Function(name) => {
                let name = name.to_ascii_lowercase();
                self.nested(|parser| parser.function(&name))
            }
            _ => None,
        }
    }

    fn nested(&mut self, parse: impl FnOnce(&mut Self) -> Option<Quantity>) -> Option<Quantity> {
        self.depth += 1;
        if self.depth > MAX_VALUE_DEPTH {
            return None;
        }
        let value = parse(self)?;
        self.depth -= 1;
        (self.next()? == Token::Close).then_some(value)
    }

    fn function(&mut self, name: &str) -> Option<Quantity> {
        let mut arguments = vec![self.sum()?];
        while self.peek() == Some(Token::Comma) {
            self.position += 1;
            arguments.push(self.sum()?);
        }
        match (name, arguments.as_slice()) {
            ("calc", [value]) => Some(*value),
            ("min", values) if !values.is_empty() => fold_absolute(values, f32::min),
            ("max", values) if !values.is_empty() => fold_absolute(values, f32::max),
            // `max(MIN, min(VAL, MAX))`: MIN wins over a smaller MAX.
            ("clamp", [low, value, high]) => {
                let value = fold_absolute(&[*value, *high], f32::min)?;
                fold_absolute(&[*low, value], f32::max)
            }
            _ => None,
        }
    }
}

fn negate(value: Quantity) -> Quantity {
    match value {
        Quantity::Number(number) => Quantity::Number(-number),
        Quantity::Length(length) => Quantity::Length(length.scale(-1.0)),
    }
}

/// `infinity * 1px` keeps only the infinite component instead of producing NaN.
fn scale_length(length: Length, factor: f32) -> Length {
    if factor.is_infinite() {
        let component = |value: f32| if value == 0.0 { 0.0 } else { value * factor };
        Length {
            pt: component(length.pt),
            percent: component(length.percent),
            em: component(length.em),
        }
    } else {
        length.scale(factor)
    }
}

fn fold_absolute(values: &[Quantity], combine: fn(f32, f32) -> f32) -> Option<Quantity> {
    let mut numbers = Vec::with_capacity(values.len());
    let mut lengths = Vec::with_capacity(values.len());
    for value in values {
        match value {
            Quantity::Number(number) => numbers.push(*number),
            Quantity::Length(length) if length.is_absolute() => lengths.push(length.pt),
            Quantity::Length(_) => return None,
        }
    }
    match (numbers.is_empty(), lengths.is_empty()) {
        (false, true) => numbers.into_iter().reduce(combine).map(Quantity::Number),
        (true, false) => lengths
            .into_iter()
            .reduce(combine)
            .map(|pt| Quantity::Length(Length::pt(pt))),
        _ => None,
    }
}

/// A name for an issue message, cut to a readable length.
pub(crate) fn truncated(name: &str) -> String {
    const MAX: usize = 64;
    if name.len() <= MAX {
        return name.to_owned();
    }
    let end = name.floor_char_boundary(MAX);
    format!("{}…", name.get(..end).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{MAX_VALUE_BYTES, Substitution, VarError, append_value, substitute_vars};

    #[test]
    fn substitution_borrows_literals_within_the_input_budget() {
        let lookup = |_: &str| Some("3pt");
        assert!(matches!(
            substitute_vars("2pt", &lookup, 32, None),
            Ok(Cow::Borrowed("2pt"))
        ));
        assert!(matches!(
            substitute_vars("var(--x)", &lookup, 32, None),
            Ok(Cow::Owned(value)) if value == "3pt"
        ));
        let oversized = "a".repeat(MAX_VALUE_BYTES + 1);
        assert_eq!(
            substitute_vars(&oversized, &lookup, 32, None),
            Err(VarError::Budget)
        );
    }

    #[test]
    fn substitution_stops_at_the_work_and_output_bounds() {
        let mut resolver = Substitution {
            lookup: &|_| Some("x"),
            cache: None,
            steps: 1,
            stack: Vec::new(),
        };
        let mut out = String::new();
        assert_eq!(
            resolver.expand("var(--a)var(--b)", 2, &mut out),
            Err(VarError::Budget)
        );
        assert_eq!(out, "x");

        let mut out = "x".repeat(MAX_VALUE_BYTES - 1);
        assert!(append_value(&mut out, "y").is_ok());
        assert_eq!(append_value(&mut out, "z"), Err(VarError::Budget));
        assert_eq!(out.len(), MAX_VALUE_BYTES);
    }
}
