use std::borrow::Borrow;

use tiny_skia_path::{LineCap, LineJoin, PathBuilder, PathSegment, PathStroker, StrokeDash};

use crate::{BezPath, PathEl, Point};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Join {
    Bevel,
    Miter,
    Round,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: f64,
    pub join: Join,
    pub miter_limit: f64,
    pub start_cap: Cap,
    pub end_cap: Cap,
    pub dash_pattern: Vec<f64>,
    pub dash_offset: f64,
}

impl Stroke {
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            join: Join::Round,
            miter_limit: 4.0,
            start_cap: Cap::Round,
            end_cap: Cap::Round,
            dash_pattern: Vec::new(),
            dash_offset: 0.0,
        }
    }

    pub const fn with_join(mut self, join: Join) -> Self {
        self.join = join;
        self
    }

    pub const fn with_miter_limit(mut self, limit: f64) -> Self {
        self.miter_limit = limit;
        self
    }

    pub const fn with_caps(mut self, cap: Cap) -> Self {
        self.start_cap = cap;
        self.end_cap = cap;
        self
    }

    pub fn with_dashes<D: Borrow<f64>>(
        mut self,
        offset: f64,
        pattern: impl IntoIterator<Item = D>,
    ) -> Self {
        self.dash_pattern = pattern.into_iter().map(|value| *value.borrow()).collect();
        self.dash_offset = offset;
        self
    }

    fn dash(&self) -> Option<StrokeDash> {
        if self.dash_pattern.is_empty() {
            return None;
        }
        let mut pattern: Vec<_> = self
            .dash_pattern
            .iter()
            .map(|&value| value as f32)
            .collect();
        if pattern.len() % 2 == 1 {
            pattern.extend_from_within(..);
        }
        let cycle: f64 = pattern.iter().map(|&value| f64::from(value)).sum();
        let phase = self.dash_offset.rem_euclid(cycle) as f32;
        StrokeDash::new(pattern, phase)
    }
}

impl Default for Stroke {
    fn default() -> Self {
        Self::new(1.0)
    }
}

#[derive(Default)]
pub struct StrokeOpts {}

#[derive(Default)]
pub struct StrokeCtx {
    output: BezPath,
    stroker: PathStroker,
}

impl std::fmt::Debug for StrokeCtx {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StrokeCtx")
            .field("output", &self.output)
            .finish_non_exhaustive()
    }
}

impl StrokeCtx {
    pub fn output(&self) -> &BezPath {
        &self.output
    }
}

pub fn stroke(
    path: impl IntoIterator<Item = PathEl>,
    style: &Stroke,
    _opts: &StrokeOpts,
    tolerance: f64,
) -> BezPath {
    let mut context = StrokeCtx::default();
    stroke_into(path, style, tolerance, &mut context);
    context.output
}

pub fn stroke_with(
    path: impl IntoIterator<Item = PathEl>,
    style: &Stroke,
    _opts: &StrokeOpts,
    tolerance: f64,
    context: &mut StrokeCtx,
) {
    #[cfg(feature = "raster-test")]
    if let Some(reference) = RASTER_STROKER.get() {
        let path: Vec<_> = path.into_iter().collect();
        context.output = reference(&path, style, tolerance);
        return;
    }
    stroke_into(path, style, tolerance, context);
}

#[cfg(feature = "raster-test")]
type RasterStroker = fn(&[PathEl], &Stroke, f64) -> BezPath;

#[cfg(feature = "raster-test")]
std::thread_local! {
    static RASTER_STROKER: std::cell::Cell<Option<RasterStroker>> = const { std::cell::Cell::new(None) };
}

/// Keep the visual suite's independent reference stroker scoped to its
/// single-threaded rasterizer. PDF generation still calls the in-tree stroker.
#[cfg(feature = "raster-test")]
pub fn with_raster_stroker<T>(reference: RasterStroker, render: impl FnOnce() -> T) -> T {
    struct Restore(Option<RasterStroker>);

    impl Drop for Restore {
        fn drop(&mut self) {
            RASTER_STROKER.set(self.0);
        }
    }

    let _restore = Restore(RASTER_STROKER.replace(Some(reference)));
    render()
}

fn stroke_into(
    path: impl IntoIterator<Item = PathEl>,
    style: &Stroke,
    tolerance: f64,
    context: &mut StrokeCtx,
) {
    context.output.truncate(0);
    let mut elements = path.into_iter().peekable();
    let Some(&PathEl::MoveTo(origin)) = elements.peek() else {
        return;
    };
    let mut builder = PathBuilder::new();
    let offset = |point: Point| {
        let relative = point - origin;
        (relative.x as f32, relative.y as f32)
    };
    for element in elements {
        match element {
            PathEl::MoveTo(p) => {
                let (x, y) = offset(p);
                builder.move_to(x, y);
            }
            PathEl::LineTo(p) => {
                let (x, y) = offset(p);
                builder.line_to(x, y);
            }
            PathEl::QuadTo(a, b) => {
                let (x1, y1) = offset(a);
                let (x, y) = offset(b);
                builder.quad_to(x1, y1, x, y);
            }
            PathEl::CurveTo(a, b, c) => {
                let (x1, y1) = offset(a);
                let (x2, y2) = offset(b);
                let (x, y) = offset(c);
                builder.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathEl::ClosePath => builder.close(),
        }
    }
    let Some(mut path) = builder.finish() else {
        return;
    };
    let resolution = (0.25 / tolerance.max(1.0e-6)).clamp(0.01, 1024.0) as f32;
    if let Some(dash) = style.dash() {
        let Some(dashed) = path.dash(&dash, resolution) else {
            return;
        };
        path = dashed;
    }
    let style = tiny_skia_path::Stroke {
        width: style.width as f32,
        miter_limit: style.miter_limit as f32,
        // PDF uses a single cap setting for both ends of a stroke.
        line_cap: match style.start_cap {
            Cap::Butt => LineCap::Butt,
            Cap::Round => LineCap::Round,
            Cap::Square => LineCap::Square,
        },
        line_join: match style.join {
            Join::Bevel => LineJoin::Bevel,
            Join::Miter => LineJoin::Miter,
            Join::Round => LineJoin::Round,
        },
        dash: None,
    };
    let Some(outline) = context.stroker.stroke(&path, &style, resolution) else {
        return;
    };
    let restore = |point: tiny_skia_path::Point| {
        origin + crate::Vec2::new(f64::from(point.x), f64::from(point.y))
    };
    context
        .output
        .extend(outline.segments().map(|element| match element {
            PathSegment::MoveTo(p) => PathEl::MoveTo(restore(p)),
            PathSegment::LineTo(p) => PathEl::LineTo(restore(p)),
            PathSegment::QuadTo(a, b) => PathEl::QuadTo(restore(a), restore(b)),
            PathSegment::CubicTo(a, b, c) => PathEl::CurveTo(restore(a), restore(b), restore(c)),
            PathSegment::Close => PathEl::ClosePath,
        }));
}
