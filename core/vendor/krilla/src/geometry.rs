//! Geometry shared by the PDF interpreter and glyph outline serializer.

mod curves;
mod path;
mod planar;
mod stroke;

pub use curves::{CubicBez, Line, Nearest, ParamCurve, ParamCurveNearest, QuadBez};
pub use path::{segments, BezPath, Circle, PathEl, PathSeg, Shape, Triangle};
pub use planar::{Affine, Point, Rect, Size, Vec2};
pub use stroke::{stroke, Cap, Join, Stroke};

#[cfg(test)]
mod tests;
