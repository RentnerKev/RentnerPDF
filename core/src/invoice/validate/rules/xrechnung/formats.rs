//! The text formats that XRechnung checks, read as the KoSIT Validator
//! reads them: IBANs, Skonto lines in the payment terms, telephone numbers,
//! email addresses, URLs and dates. Digits are ASCII digits; KoSIT also
//! takes other Unicode digits in dates, which the schemas mostly reject.

/// The text as XPath's `normalize-space()` returns it. XML text has no
/// form feed, the one ASCII white space that XPath does not collapse.
pub(super) fn normalize(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// True for an IBAN as KoSIT checks it: without white space, two capital
/// letters, two digits and up to 30 letters or digits, with a remainder of
/// 1 modulo 97. Like KoSIT, a small letter counts its code point minus 55.
pub(super) fn is_iban(text: &str) -> bool {
    let iban: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let (Some(country), Some(rest)) = (iban.get(..2), iban.get(2..)) else {
        return false;
    };
    let (Some(check), Some(account)) = (rest.get(..2), rest.get(2..)) else {
        return false;
    };
    let shape = account.len() <= 30
        && country.iter().all(u8::is_ascii_uppercase)
        && check.iter().all(u8::is_ascii_digit)
        && account.iter().all(u8::is_ascii_alphanumeric);
    shape
        && account
            .iter()
            .chain(country)
            .chain(check)
            .fold(0_u32, |remainder, &byte| {
                let value = u32::from(byte) - if byte > b'@' { 55 } else { 48 };
                (remainder * if value >= 10 { 100 } else { 10 } + value) % 97
            })
            == 1
}

/// The text after one or more digits, None without a digit.
fn after_digits(text: &str) -> Option<&str> {
    let count = text.bytes().take_while(u8::is_ascii_digit).count();
    (count > 0).then(|| &text[count..])
}

/// The text after an amount with two decimals, such as `2.50`.
fn after_amount(text: &str) -> Option<&str> {
    let fraction = after_digits(text)?.strip_prefix('.')?;
    let digits = fraction.get(..2)?;
    digits
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| &fraction[2..])
}

/// True for a normalized Skonto line such as
/// `#SKONTO#TAGE=14#PROZENT=2.00#BASISBETRAG=100.00#`, the base amount
/// optional.
fn is_skonto_line(line: &str) -> bool {
    let rest = line
        .strip_prefix("#SKONTO#TAGE=")
        .and_then(after_digits)
        .and_then(|rest| rest.strip_prefix("#PROZENT="))
        .and_then(after_amount);
    let rest = match rest.and_then(|rest| rest.strip_prefix("#BASISBETRAG=")) {
        Some(base) => after_amount(base.strip_prefix('-').unwrap_or(base)),
        None => rest,
    };
    rest == Some("#")
}

/// The text after the last tag, a `#` with a later `#` on the same line
/// (greedy, so up to the last `#` of the line); the whole text without one.
/// KoSIT checks what follows the last tag for a line break.
fn after_last_tag(text: &str) -> &str {
    let (mut start, mut from) = (0, 0);
    while let Some(offset) = text[from..].find('#') {
        let hash = from + offset + 1;
        let end = text[hash..]
            .find(['\n', '\r'])
            .map_or(text.len(), |at| hash + at);
        match text[hash..end].rfind('#') {
            Some(at) if at > 0 => {
                start = hash + at + 1;
                from = start;
            }
            _ => from = hash,
        }
    }
    &text[start..]
}

/// True for payment terms (BT-20) whose lines that start with `#` are
/// Skonto lines, the last of them followed by a line break.
pub(super) fn has_valid_skonto(terms: &str) -> bool {
    let mut tagged = terms
        .split('\n')
        .map(normalize)
        .filter(|line| line.starts_with('#'))
        .peekable();
    if tagged.peek().is_none() {
        return true;
    }
    let ends_line = after_last_tag(terms)
        .chars()
        .take_while(|character| character.is_ascii_whitespace())
        .any(|character| character == '\n');
    ends_line && tagged.all(|line| is_skonto_line(&line))
}

/// True for a telephone number with at least three digits.
pub(super) fn is_telephone(text: &str) -> bool {
    text.bytes().filter(u8::is_ascii_digit).count() >= 3
}

/// True for an email address with one `@`, no space and a domain of at
/// least two labels.
pub(super) fn is_email(text: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty() && !part.contains(|c: char| c == '@' || c.is_ascii_whitespace())
    };
    text.split_once('@').is_some_and(|(local, domain)| {
        plain(local) && domain.contains('.') && domain.split('.').all(plain)
    })
}

/// True for text that starts with a URL scheme of at least two characters
/// and a colon, such as `https:`.
pub(super) fn is_url(text: &str) -> bool {
    let bytes = text.as_bytes();
    let scheme = bytes
        .iter()
        .skip(1)
        .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-'))
        .count();
    bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme > 0
        && bytes.get(scheme + 1) == Some(&b':')
}

/// True for text of the shape, where `9` stands for a digit: `9999-99-99`
/// for a date of UBL, `99999999` for a date of CII in format 102.
pub(super) fn has_shape(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(byte, expected)| {
            if expected == b'9' {
                byte.is_ascii_digit()
            } else {
                byte == expected
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_ibans_like_kosit() {
        assert!(is_iban("DE02120300000000202051"));
        assert!(is_iban("DE02 1203 0000 0000 2020 51"));
        assert!(!is_iban("DE03120300000000202051"));
        assert!(!is_iban("de02120300000000202051"));
        assert!(!is_iban("DE0"));
        assert!(!is_iban(""));
    }

    #[test]
    fn reads_skonto_lines() {
        assert!(has_valid_skonto("Pay within 30 days."));
        assert!(has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.00#\n"));
        assert!(has_valid_skonto(
            "#SKONTO#TAGE=7#PROZENT=3.00#BASISBETRAG=-10.50#\n#SKONTO#TAGE=14#PROZENT=2.00#\nNet 30"
        ));
        assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.00#"));
        assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2#\n"));
        assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.000#\n"));
        assert!(!has_valid_skonto("#skonto#TAGE=14#PROZENT=2.00#\n"));
    }

    #[test]
    fn checks_contacts_and_urls() {
        assert!(is_telephone("+49 30 123"));
        assert!(!is_telephone("+49"));
        assert!(is_email("a.b@example.co.uk"));
        assert!(!is_email("a@example"));
        assert!(!is_email("a@@example.com"));
        assert!(!is_email("a@example..com"));
        assert!(!is_email("a b@example.com"));
        assert!(is_url("https://example.com"));
        assert!(!is_url("h:"));
        assert!(!is_url(" https://example.com"));
        assert!(has_shape("2026-12-01", "9999-99-99"));
        assert!(!has_shape("2026-12-01Z", "9999-99-99"));
    }
}
