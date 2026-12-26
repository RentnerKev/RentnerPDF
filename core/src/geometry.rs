//! Geometry shared by the PDF interpreter and glyph outline serializer.

mod curves;
pub(crate) mod matrix;
mod path;
mod planar;
mod stroke;
#[cfg(any(feature = "viewer", feature = "live-preview"))]
mod turned;

pub use curves::{CubicBez, Line, ParamCurve, QuadBez};
pub use path::{BezPath, Circle, PathEl, PathSeg, Shape, Triangle};
pub use planar::{Affine, Point, Rect, Size, Vec2};
pub use stroke::{Cap, Join, Stroke, stroke};
#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub(crate) use turned::TurnedRect;

#[cfg(test)]
mod tests;
