//! Splits one class token into variants, important flag, negative sign,
//! root, value and modifier, following the Tailwind v4 candidate grammar.

use std::borrow::Cow;

/// Value part of a functional utility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ValueSpec<'a> {
    /// Bare root: `border`, `rounded`, `grow`.
    None,
    /// `red-500`, `4`, `1.5`.
    Named(&'a str),
    /// `[42mm]` with `_` turned into spaces; optional type hint (`[length:…]`).
    Arbitrary {
        hint: Option<&'a str>,
        value: Cow<'a, str>,
    },
    /// `(--color-brand)`, optional type hint (`(length:--x)`).
    Variable {
        hint: Option<&'a str>,
        name: &'a str,
    },
}

/// Modifier after `/`: opacity for colors, line height for `text-*`, fraction denominator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Modifier<'a> {
    None,
    Named(&'a str),
    Arbitrary(Cow<'a, str>),
    Variable(&'a str),
}

/// A parsed class token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate<'a> {
    pub(crate) variants: Vec<&'a str>,
    pub(crate) important: bool,
    pub(crate) negative: bool,
    pub(crate) base: Base<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Base<'a> {
    /// `[orphans:3]`.
    ArbitraryProperty {
        property: &'a str,
        value: Cow<'a, str>,
    },
    /// Utility name without sign and important marker, for example `bg-red-500/50`.
    Utility(&'a str),
}

/// Why a token is not a syntactically valid candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CandidateError {
    Empty,
    Unbalanced,
    TooManyVariants,
}

/// Splits `text` at `:` outside brackets and parentheses.
fn split_variants(text: &str) -> Result<(Vec<&str>, &str), CandidateError> {
    let mut variants = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.checked_sub(1).ok_or(CandidateError::Unbalanced)?,
            ':' if depth == 0 => {
                variants.push(text.get(start..index).ok_or(CandidateError::Unbalanced)?);
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(CandidateError::Unbalanced);
    }
    let utility = text.get(start..).ok_or(CandidateError::Unbalanced)?;
    Ok((variants, utility))
}

pub(crate) fn parse_candidate(
    token: &str,
    max_variants: usize,
) -> Result<Candidate<'_>, CandidateError> {
    let (variants, utility) = split_variants(token)?;
    if variants.len() > max_variants {
        return Err(CandidateError::TooManyVariants);
    }
    if utility.is_empty() || variants.iter().any(|variant| variant.is_empty()) {
        return Err(CandidateError::Empty);
    }
    let (utility, trailing_important) = match utility.strip_suffix('!') {
        Some(rest) => (rest, true),
        None => (utility, false),
    };
    let (utility, leading_important) = match utility.strip_prefix('!') {
        Some(rest) => (rest, true),
        None => (utility, false),
    };
    let important = trailing_important || leading_important;
    if let Some(inner) = utility
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        let (property, value) = inner.split_once(':').ok_or(CandidateError::Unbalanced)?;
        return Ok(Candidate {
            variants,
            important,
            negative: false,
            base: Base::ArbitraryProperty {
                property: property.trim(),
                value: decode_arbitrary(value),
            },
        });
    }
    let (utility, negative) = match utility.strip_prefix('-') {
        Some(rest) => (rest, true),
        None => (utility, false),
    };
    if utility.is_empty() {
        return Err(CandidateError::Empty);
    }
    Ok(Candidate {
        variants,
        important,
        negative,
        base: Base::Utility(utility),
    })
}

/// Tailwind's arbitrary-value decoding: `_` is a space, `\_` a literal underscore.
fn decode_arbitrary(value: &str) -> Cow<'_, str> {
    if !value.contains('_') {
        return Cow::Borrowed(value);
    }
    let mut output = String::with_capacity(value.len());
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&'_') => {
                output.push('_');
                characters.next();
            }
            '_' => output.push(' '),
            other => output.push(other),
        }
    }
    Cow::Owned(output)
}

/// Splits `name/modifier` at the last `/` outside brackets and parentheses.
pub(crate) fn split_modifier(name: &str) -> (&str, Modifier<'_>) {
    let mut depth = 0usize;
    let mut slash = None;
    for (index, character) in name.char_indices() {
        match character {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '/' if depth == 0 => slash = Some(index),
            _ => {}
        }
    }
    let Some(index) = slash else {
        return (name, Modifier::None);
    };
    let (Some(head), Some(tail)) = (name.get(..index), name.get(index + 1..)) else {
        return (name, Modifier::None);
    };
    let modifier = if let Some(inner) = tail
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Modifier::Arbitrary(decode_arbitrary(inner))
    } else if let Some(inner) = tail
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        Modifier::Variable(inner)
    } else {
        Modifier::Named(tail)
    };
    (head, modifier)
}

/// If `name` ends in `-[…]` or `-(…)`, returns the root and the value.
pub(crate) fn split_bracket_value(name: &str) -> Option<(&str, ValueSpec<'_>)> {
    if let Some(stripped) = name.strip_suffix(']') {
        let open = stripped.find("-[")?;
        let root = name.get(..open)?;
        let inner = stripped.get(open + 2..)?;
        let (hint, value) = type_hint(inner);
        return Some((
            root,
            ValueSpec::Arbitrary {
                hint,
                value: decode_arbitrary(value),
            },
        ));
    }
    let stripped = name.strip_suffix(')')?;
    let open = stripped.find("-(")?;
    let root = name.get(..open)?;
    let inner = stripped.get(open + 2..)?;
    let (hint, variable) = type_hint(inner);
    variable.starts_with("--").then_some((
        root,
        ValueSpec::Variable {
            hint,
            name: variable,
        },
    ))
}

/// Splits a `type:` hint such as `length:`, `color:`, `number:` from arbitrary content.
fn type_hint(inner: &str) -> (Option<&str>, &str) {
    match inner.split_once(':') {
        Some((hint, rest))
            if !hint.is_empty()
                && hint
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character == '-')
                && !hint.starts_with('-') =>
        {
            (Some(hint), rest)
        }
        _ => (None, inner),
    }
}
