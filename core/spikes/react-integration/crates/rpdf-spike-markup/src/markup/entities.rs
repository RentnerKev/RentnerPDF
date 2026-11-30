//! Character reference decoding.
//!
//! React only emits `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&#x27;`. The decoder
//! also accepts numeric references and `&apos;`/`&nbsp;`; any other named
//! reference is rejected because it cannot come from React's escaping.

use std::borrow::Cow;

use memchr::memchr;

use crate::error::Error;

/// Decodes character references; borrows when there are none.
pub(crate) fn decode(raw: &str, offset: usize) -> Result<Cow<'_, str>, Error> {
    let Some(first) = memchr(b'&', raw.as_bytes()) else {
        return Ok(Cow::Borrowed(raw));
    };
    let mut out = String::with_capacity(raw.len());
    out.push_str(&raw[..first]);
    let mut index = first;
    while index < raw.len() {
        let rest = &raw[index..];
        let Some(end) = rest.as_bytes().iter().take(12).position(|&b| b == b';') else {
            return Err(
                Error::invalid("unterminated character reference").at_offset(offset + index)
            );
        };
        let name = &rest[1..end];
        let character = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            _ => numeric(name).ok_or_else(|| {
                Error::invalid(format!("unsupported character reference `&{name};`"))
                    .at_offset(offset + index)
            })?,
        };
        out.push(character);
        index += end + 1;
        let tail = &raw[index..];
        let next = memchr(b'&', tail.as_bytes()).unwrap_or(tail.len());
        out.push_str(&tail[..next]);
        index += next;
    }
    Ok(Cow::Owned(out))
}

fn numeric(name: &str) -> Option<char> {
    let digits = name.strip_prefix('#')?;
    let code = match digits.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => digits.parse().ok()?,
    };
    char::from_u32(code)
}
