//! Letterhead pages the engine draws itself, as PNG files.

use crate::deflate::encode_zlib;
use crate::pdf::image::{png, png_file};
use crate::viewer::Document;

/// A little less than the rasterizer draws at most.
const MAX_PIXELS: f64 = 16e6;

/// A page of a letterhead PDF at `scale` pixels per point, transparent where
/// it draws nothing. Large pages get fewer pixels. `None` for content the
/// engine's rasterizer lacks.
pub(super) fn letterhead(source: &[u8], page: usize, scale: f32) -> Option<Vec<u8>> {
    let document = Document::open_unencrypted(source.to_vec()).ok()?;
    let (width, height) = document.page_size(page)?;
    let scale = f64::from(scale).min((MAX_PIXELS / (width * height)).sqrt());
    let frame = document.render_page_transparent(page, scale, None).ok()?;
    let (width, height) = (frame.width(), frame.height());
    let mut rows = Vec::with_capacity(frame.rgba().len() + height as usize);
    for row in frame.rgba().chunks_exact((width as usize * 4).max(1)) {
        rows.push(0);
        rows.extend_from_slice(row);
    }
    let rows = encode_zlib(&rows);
    Some(png_file((width, height), 8, png::Color::Rgba, None, &rows))
}
