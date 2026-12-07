//! Geometry shared across the PDF interpreter, renderer and font stack.
//!
//! Only the operations used by those consumers are part of this crate's API.
#![forbid(unsafe_code)]

mod curves;
mod path;
mod planar;
mod stroke;

pub use curves::{CubicBez, Line, Nearest, ParamCurve, ParamCurveNearest, QuadBez};
pub use path::{BezPath, Circle, PathEl, PathSeg, Shape, Triangle, segments};
pub use planar::{Affine, Point, Rect, Size, Vec2};
pub use stroke::{Cap, Join, Stroke, StrokeCtx, StrokeOpts, stroke, stroke_with};

#[cfg(feature = "raster-test")]
pub use stroke::with_raster_stroker;
