//! Paints for filling and stroking: colours, gradients and tiling patterns.
//!
//! Scalar fields are `f32`, the precision the content stream is written in; transforms are
//! the `f64` [`Affine`] of the geometry module and are converted where they are written.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::geometry::Affine;
use crate::geometry::matrix::hash_affine;
use crate::pdf::color::{Color, luma, rgb};
use crate::pdf::num::NormalizedF32;
use crate::pdf::stream::Stream;
use crate::pdf::writer::types::{LineCapStyle, LineJoinStyle};

/// A linear gradient from `(x1, y1)` to `(x2, y2)`.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    /// The x coordinate of the start.
    pub x1: f32,
    /// The y coordinate of the start.
    pub y1: f32,
    /// The x coordinate of the end.
    pub x2: f32,
    /// The y coordinate of the end.
    pub y2: f32,
    /// A transform applied to the gradient space.
    pub transform: Affine,
    /// What happens outside of the gradient line.
    pub spread_method: SpreadMethod,
    /// The colour stops.
    pub stops: Vec<Stop>,
    /// Whether the shading is anti-aliased.
    pub anti_alias: bool,
}

impl Eq for LinearGradient {}

impl Hash for LinearGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in [self.x1, self.y1, self.x2, self.y2] {
            value.to_bits().hash(state);
        }
        hash_affine(&self.transform, state);
        self.spread_method.hash(state);
        self.stops.hash(state);
        self.anti_alias.hash(state);
    }
}

/// A radial gradient between a focal circle and an end circle. Only
/// [`SpreadMethod::Pad`] is supported.
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGradient {
    /// The x coordinate of the focal circle.
    pub fx: f32,
    /// The y coordinate of the focal circle.
    pub fy: f32,
    /// The radius of the focal circle.
    pub fr: f32,
    /// The x coordinate of the end circle.
    pub cx: f32,
    /// The y coordinate of the end circle.
    pub cy: f32,
    /// The radius of the end circle.
    pub cr: f32,
    /// A transform applied to the gradient space.
    pub transform: Affine,
    /// Ignored; the gradient always pads.
    pub spread_method: SpreadMethod,
    /// The colour stops.
    pub stops: Vec<Stop>,
    /// Whether the shading is anti-aliased.
    pub anti_alias: bool,
}

impl Eq for RadialGradient {}

impl Hash for RadialGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in [self.fx, self.fy, self.fr, self.cx, self.cy, self.cr] {
            value.to_bits().hash(state);
        }
        hash_affine(&self.transform, state);
        self.spread_method.hash(state);
        self.stops.hash(state);
        self.anti_alias.hash(state);
    }
}

/// A sweep gradient: the colours change with the angle around a centre. Angles are in degrees,
/// start on the right and increase counter-clockwise.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepGradient {
    /// The x coordinate of the centre.
    pub cx: f32,
    /// The y coordinate of the centre.
    pub cy: f32,
    /// The angle of the first stop.
    pub start_angle: f32,
    /// The angle of the last stop.
    pub end_angle: f32,
    /// A transform applied to the gradient space.
    pub transform: Affine,
    /// What happens outside of the angles.
    pub spread_method: SpreadMethod,
    /// The colour stops. A gradient without stops paints nothing.
    pub stops: Vec<Stop>,
    /// Whether the shading is anti-aliased.
    pub anti_alias: bool,
}

impl Eq for SweepGradient {}

/// A gradient once around the origin: the colours change with the angle, which starts on the
/// x axis and increases towards the y axis.
#[derive(Debug, Clone, PartialEq)]
pub struct ConicGradient {
    /// A transform applied to the gradient space.
    pub transform: Affine,
    /// The colour stops. A gradient without stops paints nothing.
    pub stops: Vec<Stop>,
}

impl Eq for ConicGradient {}

impl Hash for ConicGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash_affine(&self.transform, state);
        self.stops.hash(state);
    }
}

impl Hash for SweepGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in [self.cx, self.cy, self.start_angle, self.end_angle] {
            value.to_bits().hash(state);
        }
        hash_affine(&self.transform, state);
        self.spread_method.hash(state);
        self.stops.hash(state);
        self.anti_alias.hash(state);
    }
}

/// A tiling pattern: `stream` is repeated every `width` by `height` units.
#[derive(Debug, PartialEq, Clone)]
pub struct Pattern {
    /// The content of one tile.
    pub stream: Stream,
    /// A transform applied to the pattern space.
    pub transform: Affine,
    /// The width of a tile.
    pub width: f32,
    /// The height of a tile.
    pub height: f32,
}

impl Eq for Pattern {}

impl Hash for Pattern {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.stream.hash(state);
        hash_affine(&self.transform, state);
        self.width.to_bits().hash(state);
        self.height.to_bits().hash(state);
    }
}

#[derive(Debug, PartialEq, Eq, Hash, Clone)]
pub(crate) enum InnerPaint {
    Color(Color),
    LinearGradient(LinearGradient),
    RadialGradient(RadialGradient),
    SweepGradient(SweepGradient),
    ConicGradient(ConicGradient),
    Pattern(Arc<Pattern>),
}

/// What an area is painted with.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct Paint(pub(crate) InnerPaint);

impl Paint {
    pub(crate) fn as_rgb(&self) -> Option<rgb::Color> {
        match &self.0 {
            InnerPaint::Color(color) => Some(color.as_rgb()),
            _ => None,
        }
    }

    /// A gradient without stops paints nothing.
    pub(crate) fn is_empty_gradient(&self) -> bool {
        match &self.0 {
            InnerPaint::LinearGradient(gradient) => gradient.stops.is_empty(),
            InnerPaint::RadialGradient(gradient) => gradient.stops.is_empty(),
            InnerPaint::SweepGradient(gradient) => gradient.stops.is_empty(),
            InnerPaint::ConicGradient(gradient) => gradient.stops.is_empty(),
            InnerPaint::Color(_) | InnerPaint::Pattern(_) => false,
        }
    }

    pub(crate) fn has_stop_opacity(&self) -> bool {
        let any = |stops: &[Stop]| stops.iter().any(|stop| stop.opacity != NormalizedF32::ONE);
        match &self.0 {
            InnerPaint::LinearGradient(gradient) => any(&gradient.stops),
            InnerPaint::RadialGradient(gradient) => any(&gradient.stops),
            InnerPaint::SweepGradient(gradient) => any(&gradient.stops),
            InnerPaint::ConicGradient(gradient) => any(&gradient.stops),
            InnerPaint::Color(_) | InnerPaint::Pattern(_) => false,
        }
    }
}

impl From<rgb::Color> for Paint {
    fn from(value: rgb::Color) -> Self {
        Self(InnerPaint::Color(value.into()))
    }
}

impl From<luma::Color> for Paint {
    fn from(value: luma::Color) -> Self {
        Self(InnerPaint::Color(value.into()))
    }
}

impl From<Color> for Paint {
    fn from(value: Color) -> Self {
        Self(InnerPaint::Color(value))
    }
}

impl From<LinearGradient> for Paint {
    fn from(value: LinearGradient) -> Self {
        Self(InnerPaint::LinearGradient(value))
    }
}

impl From<RadialGradient> for Paint {
    fn from(value: RadialGradient) -> Self {
        Self(InnerPaint::RadialGradient(value))
    }
}

impl From<SweepGradient> for Paint {
    fn from(value: SweepGradient) -> Self {
        Self(InnerPaint::SweepGradient(value))
    }
}

impl From<ConicGradient> for Paint {
    fn from(value: ConicGradient) -> Self {
        Self(InnerPaint::ConicGradient(value))
    }
}

impl From<Pattern> for Paint {
    fn from(value: Pattern) -> Self {
        Self(InnerPaint::Pattern(Arc::new(value)))
    }
}

/// What happens beyond the ends of a gradient.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone, Default)]
pub enum SpreadMethod {
    /// The end colours extend.
    #[default]
    Pad,
    /// The gradient is mirrored.
    Reflect,
    /// The gradient repeats.
    Repeat,
}

/// A colour stop of a gradient.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct Stop {
    /// The position on the gradient line, from 0 to 1.
    pub offset: NormalizedF32,
    /// The colour.
    pub color: Color,
    /// The opacity.
    pub opacity: NormalizedF32,
}

/// The shape of line ends.
#[derive(Eq, PartialEq, Debug, Clone, Copy, Default, Hash)]
pub enum LineCap {
    /// Cut off at the end point.
    #[default]
    Butt,
    /// A semicircle around the end point.
    Round,
    /// Extended by half the line width.
    Square,
}

impl LineCap {
    pub(crate) fn to_pdf(self) -> LineCapStyle {
        match self {
            Self::Butt => LineCapStyle::ButtCap,
            Self::Round => LineCapStyle::RoundCap,
            Self::Square => LineCapStyle::ProjectingSquareCap,
        }
    }
}

/// The shape of line corners.
#[derive(PartialEq, Eq, Debug, Clone, Copy, Default, Hash)]
pub enum LineJoin {
    /// Sharp corners up to the miter limit.
    #[default]
    Miter,
    /// Rounded corners.
    Round,
    /// Cut-off corners.
    Bevel,
}

impl LineJoin {
    pub(crate) fn to_pdf(self) -> LineJoinStyle {
        match self {
            Self::Miter => LineJoinStyle::MiterJoin,
            Self::Round => LineJoinStyle::RoundJoin,
            Self::Bevel => LineJoinStyle::BevelJoin,
        }
    }
}

/// A dash pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeDash {
    /// Alternating lengths of dashes and gaps.
    pub array: Vec<f32>,
    /// Where in the pattern the line starts.
    pub offset: f32,
}

impl Eq for StrokeDash {}

impl Hash for StrokeDash {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in &self.array {
            value.to_bits().hash(state);
        }
        self.offset.to_bits().hash(state);
    }
}

/// How an outline is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// The paint of the line.
    pub paint: Paint,
    /// The line width.
    pub width: f32,
    /// The miter limit.
    pub miter_limit: f32,
    /// The line cap.
    pub line_cap: LineCap,
    /// The line join.
    pub line_join: LineJoin,
    /// The opacity of the line.
    pub opacity: NormalizedF32,
    /// The dash pattern, if the line is dashed.
    pub dash: Option<StrokeDash>,
}

impl Eq for Stroke {}

impl Hash for Stroke {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.paint.hash(state);
        self.width.to_bits().hash(state);
        self.miter_limit.to_bits().hash(state);
        self.line_cap.hash(state);
        self.line_join.hash(state);
        self.opacity.hash(state);
        self.dash.hash(state);
    }
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            paint: luma::Color::black().into(),
            width: 1.0,
            miter_limit: 10.0,
            line_cap: LineCap::default(),
            line_join: LineJoin::default(),
            opacity: NormalizedF32::ONE,
            dash: None,
        }
    }
}

/// Which areas of a self-intersecting path are inside.
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Default)]
pub enum FillRule {
    /// The non-zero winding rule.
    #[default]
    NonZero,
    /// The even-odd rule.
    EvenOdd,
}

/// How an area is filled.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fill {
    /// The paint of the area.
    pub paint: Paint,
    /// The opacity.
    pub opacity: NormalizedF32,
    /// The fill rule.
    pub rule: FillRule,
}

impl Default for Fill {
    fn default() -> Self {
        Self {
            paint: luma::Color::black().into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::default(),
        }
    }
}
