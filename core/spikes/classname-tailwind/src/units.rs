//! Lengths and unit conversion with browser semantics: `px` = 1/96 in = 0.75 pt.

/// Points per CSS pixel.
pub const PT_PER_PX: f32 = 0.75;
/// Points per inch.
pub const PT_PER_IN: f32 = 72.0;
/// Points per centimetre.
pub const PT_PER_CM: f32 = 72.0 / 2.54;
/// Points per millimetre.
pub const PT_PER_MM: f32 = 72.0 / 25.4;
/// Points per quarter-millimetre (`Q`).
pub const PT_PER_Q: f32 = 72.0 / 101.6;
/// Points per pica.
pub const PT_PER_PC: f32 = 12.0;

/// A CSS length as a linear combination of absolute points, percent of the
/// containing block and `em` of the element's font size.
///
/// Every `calc()` built from `+`, `-` and multiplication/division by numbers
/// stays linear in these three units, so `calc(100% - 20mm)` needs no
/// expression tree. Layout resolves it with [`Length::resolve`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Length {
    pub pt: f32,
    pub percent: f32,
    pub em: f32,
}

impl Length {
    pub const ZERO: Self = Self::pt(0.0);

    #[must_use]
    pub const fn pt(pt: f32) -> Self {
        Self {
            pt,
            percent: 0.0,
            em: 0.0,
        }
    }

    #[must_use]
    pub const fn percent(percent: f32) -> Self {
        Self {
            pt: 0.0,
            percent,
            em: 0.0,
        }
    }

    #[must_use]
    pub const fn em(em: f32) -> Self {
        Self {
            pt: 0.0,
            percent: 0.0,
            em,
        }
    }

    #[must_use]
    pub fn is_absolute(&self) -> bool {
        self.percent == 0.0 && self.em == 0.0
    }

    #[must_use]
    pub fn scale(self, factor: f32) -> Self {
        Self {
            pt: self.pt * factor,
            percent: self.percent * factor,
            em: self.em * factor,
        }
    }

    /// Absolute size in points for a containing-block size and font size.
    #[must_use]
    pub fn resolve(&self, basis_pt: f32, font_size_pt: f32) -> f32 {
        self.pt + self.percent / 100.0 * basis_pt + self.em * font_size_pt
    }

    pub(crate) fn is_finite(&self) -> bool {
        self.pt.is_finite() && self.percent.is_finite() && self.em.is_finite()
    }
}

impl std::ops::Add for Length {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            pt: self.pt + other.pt,
            percent: self.percent + other.percent,
            em: self.em + other.em,
        }
    }
}

/// Engine-wide unit settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitContext {
    /// Root font size in points; `rem` resolves against it.
    pub root_font_size_pt: f32,
}

impl UnitContext {
    /// Browser default: 16 px = 12 pt.
    pub const DEFAULT_ROOT_FONT_SIZE_PX: f32 = 16.0;

    #[must_use]
    pub fn from_root_font_size_px(px: f32) -> Self {
        Self {
            root_font_size_pt: px * PT_PER_PX,
        }
    }
}

impl Default for UnitContext {
    fn default() -> Self {
        Self::from_root_font_size_px(Self::DEFAULT_ROOT_FONT_SIZE_PX)
    }
}

/// Unit of a parsed CSS dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Number,
    Percent,
    Px,
    Rem,
    Em,
    Pt,
    Pc,
    In,
    Cm,
    Mm,
    Q,
    Fr,
    /// Valid CSS, but without a meaning on paper (`vw`, `vh`, `ch`, `ex`, …).
    Unsupported,
}

/// A number with its unit, for example `42mm`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dimension {
    pub value: f32,
    pub unit: Unit,
}

impl Dimension {
    /// Converts to a [`Length`]. Unitless numbers are only lengths when zero.
    #[must_use]
    pub fn to_length(self, units: &UnitContext) -> Option<Length> {
        let value = self.value;
        let length = match self.unit {
            Unit::Number if value == 0.0 => Length::ZERO,
            Unit::Percent => Length::percent(value),
            Unit::Px => Length::pt(value * PT_PER_PX),
            Unit::Rem => Length::pt(value * units.root_font_size_pt),
            Unit::Em => Length::em(value),
            Unit::Pt => Length::pt(value),
            Unit::Pc => Length::pt(value * PT_PER_PC),
            Unit::In => Length::pt(value * PT_PER_IN),
            Unit::Cm => Length::pt(value * PT_PER_CM),
            Unit::Mm => Length::pt(value * PT_PER_MM),
            Unit::Q => Length::pt(value * PT_PER_Q),
            Unit::Number | Unit::Fr | Unit::Unsupported => return None,
        };
        Some(length)
    }
}

/// Splits a leading CSS number from `text` and returns it with the rest.
/// Rejects `inf`, `NaN` and other forms that Rust's float parser accepts but CSS does not.
pub(crate) fn split_number(text: &str) -> Option<(f32, &str)> {
    let bytes = text.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut has_digits = end > digits_start;
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        has_digits = true;
    }
    if !has_digits {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let exponent_digits = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits {
            end = exponent_end;
        }
    }
    let (number, rest) = text.split_at_checked(end)?;
    let value: f32 = number.parse().ok()?;
    value.is_finite().then_some((value, rest))
}

/// Parses a single dimension such as `42mm`, `1.5rem`, `50%` or `2`.
#[must_use]
pub fn parse_dimension(text: &str) -> Option<Dimension> {
    let (value, unit_text) = split_number(text.trim())?;
    let unit = parse_unit(unit_text)?;
    Some(Dimension { value, unit })
}

/// Maps a unit suffix (`""`, `%`, `mm`, …) to a [`Unit`].
pub(crate) fn parse_unit(unit_text: &str) -> Option<Unit> {
    // Units are at most four ASCII letters; lowercase on the stack (hot path).
    let mut buffer = [0u8; 4];
    let slot = buffer.get_mut(..unit_text.len())?;
    slot.copy_from_slice(unit_text.as_bytes());
    slot.make_ascii_lowercase();
    let lower = std::str::from_utf8(slot).ok()?;
    let unit = match lower {
        "" => Unit::Number,
        "%" => Unit::Percent,
        "px" => Unit::Px,
        "rem" => Unit::Rem,
        "em" => Unit::Em,
        "pt" => Unit::Pt,
        "pc" => Unit::Pc,
        "in" => Unit::In,
        "cm" => Unit::Cm,
        "mm" => Unit::Mm,
        "q" => Unit::Q,
        "fr" => Unit::Fr,
        "vw" | "vh" | "vmin" | "vmax" | "svw" | "svh" | "lvw" | "lvh" | "dvw" | "dvh" | "ch"
        | "ex" | "cap" | "ic" | "lh" | "rlh" | "cqw" | "cqh" | "cqi" | "cqb" => Unit::Unsupported,
        _ => return None,
    };
    Some(unit)
}
