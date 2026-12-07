//! Rasterization for the pixel comparisons: hayro draws a page on white
//! and the pixels are compared as RGB. hayro runs on the scalar SIMD level,
//! so a PDF rasterizes to the same pixels on x86-64 and ARM64.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::page::Page;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{
    Level, Pixmap, RasterizerSettings, RenderContext, RenderSettings as RasterSettings, Resources,
    TargetInit,
};
use hayro::{RenderCache, RenderSettings, render_into};
use kurbo_oracle as reference;
use rentnerpdf_geometry::{Affine, BezPath, Cap, Join, PathEl, Point, Stroke, with_raster_stroker};

/// An RGB raster, 3 bytes per pixel, rows top to bottom.
#[derive(Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Raster {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        self.rgb.as_chunks::<3>().0[(y * self.width + x) as usize]
    }
}

/// `page` at `scale` pixels per point on white, as RGB.
pub fn rasterize_page<'a>(page: &'a Page<'a>, cache: &RenderCache<'a>, scale: f32) -> Raster {
    let (width, height) = page.render_dimensions();
    let width = (width * scale).round() as u16;
    let height = (height * scale).round() as u16;
    let mut context = RenderContext::new_with(
        width,
        height,
        RasterSettings {
            level: Level::fallback(),
            num_threads: 0,
        },
    );
    let transform = Affine::scale(f64::from(scale)) * page.initial_transform(true).to_kurbo();
    let mut pixmap = Pixmap::new(width, height);
    with_raster_stroker(reference_stroke, || {
        render_into(
            page,
            cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut context,
            transform,
        );
        context.flush();
        context.render_with(
            &mut pixmap,
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..RasterizerSettings::default()
            },
        );
    });
    // Opaque white background: premultiplied equals straight RGB.
    let (pixels, _) = pixmap.data_as_u8_slice().as_chunks::<4>();
    let rgb = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    Raster {
        width: u32::from(width),
        height: u32::from(height),
        rgb,
    }
}

fn reference_stroke(path: &[PathEl], style: &Stroke, tolerance: f64) -> BezPath {
    let point = |p: Point| reference::Point::new(p.x, p.y);
    let path = path.iter().map(|element| match *element {
        PathEl::MoveTo(p) => reference::PathEl::MoveTo(point(p)),
        PathEl::LineTo(p) => reference::PathEl::LineTo(point(p)),
        PathEl::QuadTo(a, b) => reference::PathEl::QuadTo(point(a), point(b)),
        PathEl::CurveTo(a, b, c) => reference::PathEl::CurveTo(point(a), point(b), point(c)),
        PathEl::ClosePath => reference::PathEl::ClosePath,
    });
    let cap = |cap| match cap {
        Cap::Butt => reference::Cap::Butt,
        Cap::Round => reference::Cap::Round,
        Cap::Square => reference::Cap::Square,
    };
    let style = reference::Stroke {
        width: style.width,
        join: match style.join {
            Join::Bevel => reference::Join::Bevel,
            Join::Miter => reference::Join::Miter,
            Join::Round => reference::Join::Round,
        },
        miter_limit: style.miter_limit,
        start_cap: cap(style.start_cap),
        end_cap: cap(style.end_cap),
        dash_pattern: style.dash_pattern.iter().copied().collect(),
        dash_offset: style.dash_offset,
    };
    let result = reference::stroke(path, &style, &reference::StrokeOpts::default(), tolerance);
    let point = |p: reference::Point| Point::new(p.x, p.y);
    result
        .iter()
        .map(|element| match element {
            reference::PathEl::MoveTo(p) => PathEl::MoveTo(point(p)),
            reference::PathEl::LineTo(p) => PathEl::LineTo(point(p)),
            reference::PathEl::QuadTo(a, b) => PathEl::QuadTo(point(a), point(b)),
            reference::PathEl::CurveTo(a, b, c) => PathEl::CurveTo(point(a), point(b), point(c)),
            reference::PathEl::ClosePath => PathEl::ClosePath,
        })
        .collect()
}
