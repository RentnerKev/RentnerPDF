//! Numbers, lengths and lists as SVG attributes write them.
//!
//! Numbers are scanned by their grammar and converted by the standard
//! library's correctly rounded parser, so every platform reads the same
//! value. Values that overflow `f64` are invalid.

/// A cursor over attribute text.
pub(super) struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Scanner<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            position: 0,
        }
    }

    pub(super) fn is_end(&self) -> bool {
        self.position >= self.bytes.len()
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    pub(super) fn advance(&mut self) {
        self.position = self.position.saturating_add(1).min(self.bytes.len());
    }

    /// The text from the cursor on; empty when the cursor is not on a
    /// character boundary.
    pub(super) fn rest(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    pub(super) fn skip_spaces(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.advance();
        }
    }

    /// Spaces, at most one comma, spaces.
    pub(super) fn skip_separator(&mut self) {
        self.skip_spaces();
        if self.peek() == Some(b',') {
            self.advance();
            self.skip_spaces();
        }
    }

    /// Consumes `byte` if it is next.
    pub(super) fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.advance();
            return true;
        }
        false
    }

    /// A number at the cursor; on failure the cursor stays.
    pub(super) fn number(&mut self) -> Option<f64> {
        let start = self.position;
        let mut end = start;
        let at = |index: usize| self.bytes.get(index).copied();
        if matches!(at(end), Some(b'+' | b'-')) {
            end += 1;
        }
        let digits_start = end;
        while at(end).is_some_and(|byte| byte.is_ascii_digit()) {
            end += 1;
        }
        let mut digits = end - digits_start;
        if at(end) == Some(b'.') {
            let fraction = end + 1;
            let mut fraction_end = fraction;
            while at(fraction_end).is_some_and(|byte| byte.is_ascii_digit()) {
                fraction_end += 1;
            }
            // `1.` is a number too, `.` alone is not.
            if fraction_end > fraction || digits > 0 {
                digits += fraction_end - fraction;
                end = fraction_end;
            }
        }
        if digits == 0 {
            return None;
        }
        // An exponent only when digits follow: `1em` is a length.
        if matches!(at(end), Some(b'e' | b'E')) {
            let mut exponent = end + 1;
            if matches!(at(exponent), Some(b'+' | b'-')) {
                exponent += 1;
            }
            if at(exponent).is_some_and(|byte| byte.is_ascii_digit()) {
                while at(exponent).is_some_and(|byte| byte.is_ascii_digit()) {
                    exponent += 1;
                }
                end = exponent;
            }
        }
        let text = std::str::from_utf8(self.bytes.get(start..end)?).ok()?;
        let value: f64 = text.parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        self.position = end;
        Some(value)
    }

    /// An arc flag: `0` or `1`, which needs no separator before the next
    /// number.
    pub(super) fn flag(&mut self) -> Option<bool> {
        let flag = match self.peek()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.advance();
        Some(flag)
    }
}

/// XML white space.
pub(super) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0C)
}

/// A whole attribute as one number.
pub(super) fn parse_number(text: &str) -> Option<f64> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let value = scanner.number()?;
    scanner.skip_spaces();
    scanner.is_end().then_some(value)
}

/// A number or percentage (`0.5`, `50%`), as opacities and gradient
/// offsets write them, as a fraction.
pub(super) fn parse_fraction(text: &str) -> Option<f64> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let mut value = scanner.number()?;
    if scanner.eat(b'%') {
        value /= 100.0;
    }
    scanner.skip_spaces();
    scanner.is_end().then_some(value)
}

/// A list of numbers separated by spaces and/or commas; reading stops at
/// the first error, keeping what came before (`points`, `viewBox`).
pub(super) fn parse_numbers(text: &str) -> Vec<f64> {
    let mut scanner = Scanner::new(text);
    let mut numbers = Vec::new();
    scanner.skip_spaces();
    while let Some(number) = scanner.number() {
        numbers.push(number);
        scanner.skip_separator();
    }
    numbers
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    None,
    Px,
    Pt,
    Pc,
    Mm,
    Cm,
    In,
    Em,
    Ex,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Length {
    pub(super) value: f64,
    pub(super) unit: Unit,
}

impl Length {
    pub(super) const ZERO: Self = Self {
        value: 0.0,
        unit: Unit::None,
    };

    pub(super) const fn user(value: f64) -> Self {
        Self {
            value,
            unit: Unit::None,
        }
    }

    pub(super) const fn percent(value: f64) -> Self {
        Self {
            value,
            unit: Unit::Percent,
        }
    }
}

/// Length units by their suffix, compared without regard to ASCII case. The
/// order matters where a scanner matches them as prefixes.
pub(super) const UNIT_SUFFIXES: [(&str, Unit); 9] = [
    ("px", Unit::Px),
    ("pt", Unit::Pt),
    ("pc", Unit::Pc),
    ("mm", Unit::Mm),
    ("cm", Unit::Cm),
    ("in", Unit::In),
    ("em", Unit::Em),
    ("ex", Unit::Ex),
    ("%", Unit::Percent),
];

impl Scanner<'_> {
    /// A length at the cursor: a number and an optional unit.
    pub(super) fn length(&mut self) -> Option<Length> {
        let value = self.number()?;
        let rest = self.rest();
        let mut unit = Unit::None;
        for (suffix, candidate) in UNIT_SUFFIXES {
            if rest
                .get(..suffix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(suffix))
            {
                unit = candidate;
                for _ in 0..suffix.len() {
                    self.advance();
                }
                break;
            }
        }
        Some(Length { value, unit })
    }
}

/// A whole attribute as one length.
pub(super) fn parse_length(text: &str) -> Option<Length> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let length = scanner.length()?;
    scanner.skip_spaces();
    scanner.is_end().then_some(length)
}

/// A list of lengths separated by spaces and/or commas; `None` if any
/// item is invalid (`stroke-dasharray`).
pub(super) fn parse_lengths(text: &str) -> Option<Vec<Length>> {
    let mut scanner = Scanner::new(text);
    let mut lengths = Vec::new();
    scanner.skip_spaces();
    while !scanner.is_end() {
        lengths.push(scanner.length()?);
        scanner.skip_separator();
    }
    Some(lengths)
}

/// User units (CSS pixels) per unit of an absolute length.
pub(super) fn absolute_factor(unit: Unit) -> Option<f64> {
    match unit {
        Unit::None | Unit::Px => Some(1.0),
        Unit::Pt => Some(4.0 / 3.0),
        Unit::Pc => Some(16.0),
        Unit::Mm => Some(96.0 / 25.4),
        Unit::Cm => Some(96.0 / 2.54),
        Unit::In => Some(96.0),
        Unit::Em | Unit::Ex | Unit::Percent => None,
    }
}
