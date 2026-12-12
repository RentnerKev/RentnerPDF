//! Geometry shared by the PDF interpreter and glyph outline serializer.

mod curves;
pub(crate) mod matrix;
mod path;
mod planar;
mod stroke;

pub use curves::{CubicBez, Line, Nearest, ParamCurve, ParamCurveNearest, QuadBez};
pub use path::{BezPath, Circle, PathEl, PathSeg, Shape, Triangle, segments};
pub use planar::{Affine, Point, Rect, Size, Vec2};
pub use stroke::{Cap, Join, Stroke, stroke};

#[cfg(test)]
mod tests;
