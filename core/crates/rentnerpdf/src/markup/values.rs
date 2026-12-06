//! Attribute values and text: character references, white space, and the
//! value types of the dialect (strings, booleans, integers, keywords, JSON).

use std::borrow::Cow;
use std::str::FromStr;

use crate::decode::wire::{self, Keyword, ReadJson};

/// Why a value is invalid; the caller adds the attribute and element.
pub(super) type ValueError = String;

/// The longest character reference: `&#x10FFFF;` and `&#1114111;` have
/// ten bytes including `&` and `;`.
const MAX_REFERENCE: usize = 10;

/// Decodes the character references React writes (`&amp; &lt; &gt; &quot;
/// &#x27;`) plus `&apos;`, `&nbsp;` and numeric references; borrows the
/// text when it has none.
pub(super) fn decode(raw: &str) -> Result<Cow<'_, str>, ValueError> {
    if !raw.contains('&') {
        return Ok(Cow::Borrowed(raw));
    }
    let mut decoded = String::with_capacity(raw.len());
    decode_into(raw, &mut decoded)?;
    Ok(Cow::Owned(decoded))
}

/// Appends `raw` with its character references decoded to `out`.
pub(super) fn decode_into(raw: &str, out: &mut String) -> Result<(), ValueError> {
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(rest.get(..amp).unwrap_or_default());
        let reference = rest.get(amp + 1..).unwrap_or_default();
        let Some(semicolon) = reference
            .bytes()
            .take(MAX_REFERENCE)
            .position(|byte| byte == b';')
        else {
            return Err(format!(
                "`&` must start a character reference such as `&amp;`; found {}",
                quote(rest.get(amp..).unwrap_or_default())
            ));
        };
        let name = reference.get(..semicolon).unwrap_or_default();
        out.push(reference_char(name)?);
        rest = reference.get(semicolon + 1..).unwrap_or_default();
    }
    out.push_str(rest);
    Ok(())
}

fn reference_char(name: &str) -> Result<char, ValueError> {
    let named = match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => None,
    };
    if let Some(character) = named {
        return Ok(character);
    }
    let code = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        hex.bytes()
            .all(|byte| byte.is_ascii_hexdigit())
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten()
    } else if let Some(decimal) = name.strip_prefix('#') {
        decimal
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| decimal.parse::<u32>().ok())
            .flatten()
    } else {
        return Err(format!(
            "`&{name};` is not supported; the markup uses `&amp; &lt; &gt; &quot; &apos; &nbsp;` and numeric references"
        ));
    };
    code.filter(|code| *code != 0)
        .and_then(char::from_u32)
        .ok_or_else(|| format!("`&{name};` is not a valid character"))
}

/// White space as JavaScript's `\s` matches it, which decides whether text
/// between boxes is ignored, as in the own JSX runtime.
pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(|character| {
        matches!(
            character,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// A string for messages: JSON-quoted, at most 40 characters.
pub(super) fn quote(text: &str) -> String {
    let shortened = if text.chars().count() > 40 {
        let mut short: String = text.chars().take(37).collect();
        short.push_str("...");
        Cow::Owned(short)
    } else {
        Cow::Borrowed(text)
    };
    let mut quoted = String::with_capacity(shortened.len() + 2);
    wire::write_quoted(&mut quoted, &shortened);
    quoted
}

/// A string attribute.
pub(super) fn string(raw: &str) -> Result<String, ValueError> {
    decode(raw).map(Cow::into_owned)
}

/// `""` or `"true"` is `true`, `"false"` is `false`.
pub(super) fn boolean(raw: &str) -> Result<bool, ValueError> {
    match raw {
        "" | "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!(
            "{} is not a boolean; write \"\" or \"true\" for true, \"false\" for false",
            quote(raw)
        )),
    }
}

/// A decimal integer; `negative` allows a leading `-`.
pub(super) fn integer<T: FromStr>(raw: &str, negative: bool) -> Result<T, ValueError> {
    let digits = if negative {
        raw.strip_prefix('-').unwrap_or(raw)
    } else {
        raw
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("{} is not an integer", quote(raw)));
    }
    raw.parse()
        .map_err(|_| format!("{} is out of range", quote(raw)))
}

/// A keyword such as landscape or lower-roman, using the IR's names.
pub(super) fn keyword<T: Keyword>(raw: &str) -> Result<T, ValueError> {
    T::from_keyword(&decode(raw)?)
}

/// A JSON attribute with the same typed rules as the document IR.
pub(super) fn json<T: ReadJson>(raw: &str) -> Result<T, ValueError> {
    let value = decode(raw)?;
    let bytes = value.as_bytes();
    wire::from_slice(bytes).map_err(|error| error.message(bytes))
}

/// Debug ids that React's development build writes: decimal digits.
pub(super) fn debug_id(raw: &str) -> Result<&str, ValueError> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("{} is not a debug id (decimal digits)", quote(raw)));
    }
    Ok(raw)
}
