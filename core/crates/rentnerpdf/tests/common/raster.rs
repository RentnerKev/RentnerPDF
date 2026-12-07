//! Rasterization for the pixel comparisons: hayro draws a page on white
//! and the pixels are compared as RGB. hayro runs on the scalar SIMD level,
//! so a PDF rasterizes to the same pixels on x86-64 and ARM64.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{
    Level, Pixmap, RasterizerSettings, RenderContext, RenderSettings as RasterSettings, Resources,
    TargetInit,
};
use hayro::{RenderCache, RenderSettings, render_into};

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
    render_into(
        page,
        cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &mut context,
        transform,
    );
    context.flush();
    let mut pixmap = Pixmap::new(width, height);
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..RasterizerSettings::default()
        },
    );
    // Opaque white background: premultiplied equals straight RGB.
    let (pixels, _) = pixmap.data_as_u8_slice().as_chunks::<4>();
    let rgb = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    Raster {
        width: u32::from(width),
        height: u32::from(height),
        rgb,
    }
}
