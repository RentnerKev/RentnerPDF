//! Affine transforms: the `transform` property and attribute,
//! `transform-origin`, viewBox mapping and the arithmetic the converter
//! needs.
//!
//! Rotations and skews use [`sin_cos_degrees`], a polynomial of basic
//! arithmetic instead of the platform's math library, so native and
//! WebAssembly builds compute the same bits (the C libraries' `sin` and
//! `cos` may differ in the last place).

use std::sync::Arc;

use super::number::{Length, Scanner, Unit, absolute_factor, parse_length};
use crate::display::Affine;

/// `[a b c d e f]` in `f64`: `(x, y)` maps to `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Matrix {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) c: f64,
    pub(super) d: f64,
    pub(super) e: f64,
    pub(super) f: f64,
}

impl Matrix {
    pub(super) const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    pub(super) const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    pub(super) const fn translate(x: f64, y: f64) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, x, y)
    }

    pub(super) const fn scale(x: f64, y: f64) -> Self {
        Self::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }

    /// Maps the unit square to the rectangle `(x, y, width, height)`, as
    /// `objectBoundingBox` units do.
    pub(super) const fn from_box(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self::new(width, 0.0, 0.0, height, x, y)
    }

    fn rotate(degrees: f64) -> Self {
        let (sin, cos) = sin_cos_degrees(degrees);
        Self::new(cos, sin, -sin, cos, 0.0, 0.0)
    }

    /// `self` applied after `inner`: the transform of a child (`inner`)
    /// inside a parent (`self`).
    #[must_use]
    pub(super) fn then(self, inner: Self) -> Self {
        Self::new(
            self.a * inner.a + self.c * inner.b,
            self.b * inner.a + self.d * inner.b,
            self.a * inner.c + self.c * inner.d,
            self.b * inner.c + self.d * inner.d,
            self.a * inner.e + self.c * inner.f + self.e,
            self.b * inner.e + self.d * inner.f + self.f,
        )
    }

    pub(super) fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub(super) fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Whether the transform keeps areas (a singular one collapses them to
    /// a line or point, so nothing it transforms is visible) and is finite.
    pub(super) fn is_invertible(&self) -> bool {
        self.to_affine().is_some()
    }

    pub(super) fn to_affine(self) -> Option<Affine> {
        let values = [self.a, self.b, self.c, self.d, self.e, self.f].map(|value| value as f32);
        let [a, b, c, d, _, _] = values;
        ((a * d - b * c).is_normal() && values.iter().all(|value| value.is_finite()))
            .then_some(Affine(values))
    }
}

/// A transform attribute without relative lengths (`gradientTransform`);
/// `None` for invalid values (the element is then drawn untransformed, as
/// browsers do).
pub(super) fn parse_transform(text: &str) -> Option<Matrix> {
    let list = parse_transform_list(text).ok()?;
    let mut absolute = true;
    let matrix = list.resolve(|x, y| {
        let user = |length: Length| absolute_factor(length.unit).map(|factor| length.value * factor);
        match (user(x), user(y)) {
            (Some(x), Some(y)) => (x, y),
            _ => {
                absolute = false;
                (0.0, 0.0)
            }
        }
    });
    absolute.then_some(matrix)
}

/// The `transform` property with its lengths unresolved. SVG 2 makes the
/// `transform` attribute its presentation attribute, so one value accepts
/// both syntaxes: unitless numbers and `rotate(angle cx cy)` of the
/// attribute, units and the `translateX()` family of CSS. An empty list is
/// `none`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TransformList(Arc<[Step]>);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Fixed(Matrix),
    /// A translation that may depend on the font size or the view box.
    Translate(Length, Length),
}

/// Why a `transform` value is not used; the earlier value then stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TransformError {
    Invalid,
    /// 3D functions, which a flat drawing cannot show.
    ThreeD,
}

impl TransformList {
    pub(super) fn is_none(&self) -> bool {
        self.0.is_empty()
    }

    /// The matrix, with `length` resolving a translation to user units.
    pub(super) fn resolve(&self, mut length: impl FnMut(Length, Length) -> (f64, f64)) -> Matrix {
        self.0
            .iter()
            .fold(Matrix::IDENTITY, |matrix, step| match *step {
                Step::Fixed(step) => matrix.then(step),
                Step::Translate(x, y) => {
                    let (x, y) = length(x, y);
                    matrix.then(Matrix::translate(x, y))
                }
            })
    }
}

/// Functions that need a third dimension.
const THREE_D: [&str; 9] = [
    "matrix3d",
    "translate3d",
    "translatez",
    "scale3d",
    "scalez",
    "rotate3d",
    "rotatex",
    "rotatey",
    "perspective",
];

/// A `transform` attribute or declaration.
pub(super) fn parse_transform_list(text: &str) -> Result<TransformList, TransformError> {
    if text.trim().eq_ignore_ascii_case("none") {
        return Ok(TransformList::default());
    }
    let mut scanner = Scanner::new(text);
    let mut steps = Vec::new();
    scanner.skip_spaces();
    while !scanner.is_end() {
        let rest = scanner.rest();
        let open = rest.find('(').ok_or(TransformError::Invalid)?;
        let name = rest.get(..open).unwrap_or_default().trim().to_ascii_lowercase();
        for _ in 0..=open {
            scanner.advance();
        }
        let mut arguments = [(0.0, ""); 6];
        let mut len = 0;
        scanner.skip_spaces();
        while let Some(argument) = argument(&mut scanner) {
            *arguments.get_mut(len).ok_or(TransformError::Invalid)? = argument;
            len += 1;
            scanner.skip_separator();
        }
        if !scanner.eat(b')') {
            return Err(TransformError::Invalid);
        }
        if THREE_D.contains(&name.as_str()) {
            return Err(TransformError::ThreeD);
        }
        function(&name, arguments.get(..len).unwrap_or_default(), &mut steps)
            .ok_or(TransformError::Invalid)?;
        scanner.skip_separator();
    }
    Ok(TransformList(Arc::from(steps)))
}

/// A number and its unit: letters or `%`, possibly empty.
fn argument<'a>(scanner: &mut Scanner<'a>) -> Option<(f64, &'a str)> {
    let value = scanner.number()?;
    let rest = scanner.rest();
    let len = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_alphabetic() || *byte == b'%')
        .count();
    for _ in 0..len {
        scanner.advance();
    }
    Some((value, rest.get(..len)?))
}

/// Appends the steps of one transform function.
fn function(name: &str, arguments: &[(f64, &str)], steps: &mut Vec<Step>) -> Option<()> {
    let skew = |x: f64, y: f64| Some(Matrix::new(1.0, tan_degrees(y)?, tan_degrees(x)?, 1.0, 0.0, 0.0));
    let matrix = match (name, arguments) {
        ("matrix", &[a, b, c, d, e, f]) => Matrix::new(
            number(a)?,
            number(b)?,
            number(c)?,
            number(d)?,
            number(e)?,
            number(f)?,
        ),
        ("scale", &[x]) => {
            let x = factor(x)?;
            Matrix::scale(x, x)
        }
        ("scale", &[x, y]) => Matrix::scale(factor(x)?, factor(y)?),
        ("scalex", &[x]) => Matrix::scale(factor(x)?, 1.0),
        ("scaley", &[y]) => Matrix::scale(1.0, factor(y)?),
        ("rotate" | "rotatez", &[angle]) => Matrix::rotate(degrees(angle)?),
        ("skew" | "skewx", &[x]) => skew(degrees(x)?, 0.0)?,
        ("skew", &[x, y]) => skew(degrees(x)?, degrees(y)?)?,
        ("skewy", &[y]) => skew(0.0, degrees(y)?)?,
        ("translate" | "translatex", &[x]) => {
            steps.push(Step::Translate(length(x)?, Length::ZERO));
            return Some(());
        }
        ("translate", &[x, y]) => {
            steps.push(Step::Translate(length(x)?, length(y)?));
            return Some(());
        }
        ("translatey", &[y]) => {
            steps.push(Step::Translate(Length::ZERO, length(y)?));
            return Some(());
        }
        // The attribute's rotation about a center.
        ("rotate", &[angle, x, y]) => {
            let (angle, x, y) = (degrees(angle)?, length(x)?, length(y)?);
            let negate = |length: Length| Length {
                value: -length.value,
                unit: length.unit,
            };
            steps.extend([
                Step::Translate(x, y),
                Step::Fixed(Matrix::rotate(angle)),
                Step::Translate(negate(x), negate(y)),
            ]);
            return Some(());
        }
        _ => return None,
    };
    match steps.last_mut() {
        Some(Step::Fixed(last)) => *last = last.then(matrix),
        _ => steps.push(Step::Fixed(matrix)),
    }
    Some(())
}

fn number((value, unit): (f64, &str)) -> Option<f64> {
    unit.is_empty().then_some(value)
}

/// A scale factor: a number or a percentage.
fn factor((value, unit): (f64, &str)) -> Option<f64> {
    match unit {
        "" => Some(value),
        "%" => Some(value / 100.0),
        _ => None,
    }
}

/// An angle in degrees; unitless numbers are degrees, as in the attribute.
fn degrees((value, unit): (f64, &str)) -> Option<f64> {
    const UNITS: [(&str, f64); 5] = [
        ("", 1.0),
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / std::f64::consts::PI),
        ("turn", 360.0),
    ];
    let (_, factor) = UNITS
        .iter()
        .find(|(name, _)| unit.eq_ignore_ascii_case(name))?;
    let degrees = value * factor;
    degrees.is_finite().then_some(degrees)
}

/// A length; unitless numbers are user units, as in the attribute.
fn length((value, unit): (f64, &str)) -> Option<Length> {
    const UNITS: [(&str, Unit); 10] = [
        ("", Unit::None),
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
    let (_, unit) = UNITS
        .iter()
        .find(|(name, _)| unit.eq_ignore_ascii_case(name))?;
    Some(Length { value, unit: *unit })
}

/// `transform-origin`: the point a transform turns and scales about, in
/// lengths of the reference box. A third (z) value is accepted and
/// ignored, since the drawing is flat.
pub(super) fn parse_origin(text: &str) -> Option<(Length, Length)> {
    #[derive(Clone, Copy)]
    enum Part {
        X(Length),
        Y(Length),
        Center,
        Length(Length),
    }
    let center = Length::percent(50.0);
    let part = |text: &str| match text.to_ascii_lowercase().as_str() {
        "left" => Some(Part::X(Length::percent(0.0))),
        "right" => Some(Part::X(Length::percent(100.0))),
        "top" => Some(Part::Y(Length::percent(0.0))),
        "bottom" => Some(Part::Y(Length::percent(100.0))),
        "center" => Some(Part::Center),
        _ => parse_length(text).map(Part::Length),
    };
    let x = |part: Part| match part {
        Part::X(length) | Part::Length(length) => Some(length),
        Part::Center => Some(center),
        Part::Y(_) => None,
    };
    let y = |part: Part| match part {
        Part::Y(length) | Part::Length(length) => Some(length),
        Part::Center => Some(center),
        Part::X(_) => None,
    };
    let parts: Vec<&str> = text.split_ascii_whitespace().collect();
    let (first, second) = match parts.as_slice() {
        [one] => {
            return match part(one)? {
                Part::Y(length) => Some((center, length)),
                Part::X(length) | Part::Length(length) => Some((length, center)),
                Part::Center => Some((center, center)),
            };
        }
        [first, second] => (part(first)?, part(second)?),
        [first, second, depth] => {
            parse_length(depth).filter(|depth| depth.unit != Unit::Percent)?;
            (part(first)?, part(second)?)
        }
        _ => return None,
    };
    if let (Some(x), Some(y)) = (x(first), y(second)) {
        return Some((x, y));
    }
    // Keywords may come in either order: `top left`.
    let keyword = |part: Part| !matches!(part, Part::Length(_));
    if keyword(first) && keyword(second) {
        return Some((x(second)?, y(first)?));
    }
    None
}

fn tan_degrees(degrees: f64) -> Option<f64> {
    let (sin, cos) = sin_cos_degrees(degrees);
    // 90° and 270° have no tangent.
    (cos.abs() > 1e-12).then(|| sin / cos)
}

/// Sine and cosine of an angle in degrees, exact at multiples of 90° and
/// within a few units in the last place elsewhere, computed with basic
/// arithmetic only (bit-identical on every IEEE 754 platform).
pub(super) fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() {
        return (0.0, 1.0);
    }
    let turn = degrees.rem_euclid(360.0);
    // The nearest multiple of 90° and the rest in `-45..=45`.
    let quadrant = (turn / 90.0).round();
    let rest = turn - quadrant * 90.0;
    let x = rest * (std::f64::consts::PI / 180.0);
    let (sin, cos) = if rest == 0.0 {
        (0.0, 1.0)
    } else {
        (sin_series(x), cos_series(x))
    };
    match quadrant as u8 % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// Taylor series for `|x| <= π/4`, to the term below `f64` precision.
fn sin_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..=10_u32 {
        let k = f64::from(2 * n * (2 * n + 1));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

fn cos_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..=10_u32 {
        let k = f64::from((2 * n - 1) * (2 * n));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

/// `preserveAspectRatio`: how a viewBox fits a viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AspectRatio {
    /// `None` stretches (`none`), otherwise the alignment of each axis
    /// (`0.0` min, `0.5` mid, `1.0` max).
    pub(crate) align: Option<(f64, f64)>,
    pub(crate) slice: bool,
}

impl Default for AspectRatio {
    fn default() -> Self {
        Self {
            align: Some((0.5, 0.5)),
            slice: false,
        }
    }
}

/// `preserveAspectRatio`; invalid values give the default
/// `xMidYMid meet`.
pub(super) fn parse_aspect_ratio(value: Option<&str>) -> AspectRatio {
    let Some(value) = value else {
        return AspectRatio::default();
    };
    let mut tokens = value.split_whitespace().peekable();
    // `defer` only applies to `<image>` elements referencing SVGs.
    if tokens.peek() == Some(&"defer") {
        tokens.next();
    }
    let Some(align) = tokens.next() else {
        return AspectRatio::default();
    };
    let slice = match tokens.next() {
        None | Some("meet") => false,
        Some("slice") => true,
        Some(_) => return AspectRatio::default(),
    };
    if tokens.next().is_some() {
        return AspectRatio::default();
    }
    if align == "none" {
        return AspectRatio { align: None, slice };
    }
    let axis = |value: &str| match value {
        "Min" => Some(0.0),
        "Mid" => Some(0.5),
        "Max" => Some(1.0),
        _ => None,
    };
    let position = align
        .strip_prefix('x')
        .and_then(|rest| rest.get(..3).zip(rest.get(3..)))
        .and_then(|(x, rest)| Some((axis(x)?, axis(rest.strip_prefix('Y')?)?)));
    match position {
        Some(align) => AspectRatio {
            align: Some(align),
            slice,
        },
        None => AspectRatio::default(),
    }
}

/// A `viewBox`: `x y width height` with a positive size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ViewBox {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

pub(super) fn parse_view_box(value: Option<&str>) -> Option<ViewBox> {
    let numbers = super::number::parse_numbers(value?);
    let [x, y, width, height] = numbers.as_slice() else {
        return None;
    };
    (*width > 0.0 && *height > 0.0).then_some(ViewBox {
        x: *x,
        y: *y,
        width: *width,
        height: *height,
    })
}

/// The transform that fits `view_box` into a viewport of `width` ×
/// `height` at the origin.
pub(super) fn view_box_transform(
    view_box: ViewBox,
    aspect: AspectRatio,
    width: f64,
    height: f64,
) -> Matrix {
    let sx = width / view_box.width;
    let sy = height / view_box.height;
    let Some((align_x, align_y)) = aspect.align else {
        return Matrix::scale(sx, sy).then(Matrix::translate(-view_box.x, -view_box.y));
    };
    let scale = if aspect.slice { sx.max(sy) } else { sx.min(sy) };
    let x = (width - view_box.width * scale) * align_x;
    let y = (height - view_box.height * scale) * align_y;
    Matrix::translate(x, y)
        .then(Matrix::scale(scale, scale))
        .then(Matrix::translate(-view_box.x, -view_box.y))
}
