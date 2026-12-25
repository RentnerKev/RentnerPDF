//! Runs the PDF output's SVG glyph callback through the engine's bounded SVG converter.

mod gzip;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use crate::fonts::sfnt::GlyphId;
use crate::pdf::Surface;
use crate::pdf::rgb;

use super::vector;
use crate::assets::Assets;
use crate::cancel::CancelToken;
use crate::display::Drawing;
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::svg::{Glyph, GlyphBudget, MAX_ELEMENTS, PreparedGlyph};
use crate::text::FontRegistry;

/// The byte ceiling still applies with unlimited user-configured limits.
const MAX_SVG_GLYPH_BYTES: usize = 64 * 1024 * 1024;
/// Bound the extra retained parsed data independently of logical render work.
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;

thread_local! {
    // The PDF output calls the hook synchronously on the render thread.
    // Its signature is a function pointer with no field for caller state.
    static GLYPHS: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub(super) struct Scope(Option<State>);

impl Scope {
    pub(super) fn new(
        fonts: &FontRegistry,
        assets: &Assets,
        limits: &Limits,
        cancel: &CancelToken,
    ) -> Option<Self> {
        let state = State::new(fonts, assets, limits, cancel)?;
        Some(Self(GLYPHS.replace(Some(state))))
    }

    /// The callback returns `None` for fallback. Report a hard error after
    /// the PDF output returns, because its callback has no `Result` variant.
    pub(super) fn check(&self) -> Result<(), Error> {
        GLYPHS.with_borrow_mut(|slot| {
            slot.as_mut()
                .and_then(|state| state.error.take())
                .map_or(Ok(()), Err)
        })
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        GLYPHS.replace(self.0.take());
    }
}

struct State {
    sources: Vec<Range<usize>>,
    limits: Limits,
    cancel: CancelToken,
    bytes: usize,
    work: GlyphBudget,
    prepared: HashMap<(usize, usize), Box<PreparedGlyph>>,
    cache_bytes: usize,
    error: Option<Error>,
}

/// Converts the SVG glyphs of a live preview, which has no PDF surface.
#[cfg(feature = "live-preview")]
pub(crate) struct SvgGlyphs(Option<State>);

#[cfg(feature = "live-preview")]
impl SvgGlyphs {
    pub(crate) fn new(
        fonts: &FontRegistry,
        assets: &Assets,
        limits: &Limits,
        cancel: &CancelToken,
    ) -> Self {
        Self(State::new(fonts, assets, limits, cancel))
    }

    /// The drawing of a glyph in font units, y down; `None` for a document
    /// the converter cannot draw.
    pub(crate) fn drawing(
        &mut self,
        document: &[u8],
        color: rgb::Color,
        id: GlyphId,
        units_per_em: f32,
    ) -> Result<Option<Drawing>, Error> {
        let Some(state) = &mut self.0 else {
            return Ok(None);
        };
        let drawing = state.convert(document, selector(color, id, (units_per_em, units_per_em)));
        state.error.take().map_or(Ok(drawing), Err)
    }
}

impl State {
    /// `None` when no font has SVG glyphs.
    fn new(
        fonts: &FontRegistry,
        assets: &Assets,
        limits: &Limits,
        cancel: &CancelToken,
    ) -> Option<Self> {
        let sources = fonts.svg_glyph_sources();
        if sources.is_empty() {
            return None;
        }
        Some(Self {
            sources,
            limits: *limits,
            cancel: cancel.clone(),
            bytes: assets.remaining_asset_bytes.min(MAX_SVG_GLYPH_BYTES),
            work: GlyphBudget {
                elements: limits.max_svg_elements.min(MAX_ELEMENTS),
                pixels: assets.remaining_image_pixels,
            },
            prepared: HashMap::new(),
            cache_bytes: 0,
            error: None,
        })
    }

    fn convert(&mut self, data: &[u8], glyph: Glyph) -> Option<Drawing> {
        let bytes = data.as_ptr_range();
        if self.error.is_some()
            || !self
                .sources
                .iter()
                .any(|source| source.start <= bytes.start.addr() && bytes.end.addr() <= source.end)
        {
            return None;
        }
        let drawing = self.draw(data, glyph, (bytes.start.addr(), bytes.end.addr()));
        match drawing {
            Ok(drawing) => Some(drawing),
            Err(error) => {
                if error.code() != ErrorCode::UnsupportedImage {
                    self.error = Some(error);
                }
                None
            }
        }
    }

    fn draw(&mut self, data: &[u8], glyph: Glyph, key: (usize, usize)) -> Result<Drawing, Error> {
        if let Some(prepared) = self.prepared.get(&key) {
            self.cancel.check()?;
            charge(&mut self.bytes, data.len())?;
            if data.starts_with(&gzip::MAGIC) {
                charge(&mut self.bytes, prepared.len())?;
            }
            return prepared.convert(glyph, &self.limits, &self.cancel, &mut self.work);
        }
        let source = decode(data, &mut self.bytes, &self.cancel)?;
        let prepared = PreparedGlyph::prepare(source.into_owned(), &self.limits, &self.work)?;
        let drawing = prepared.convert(glyph, &self.limits, &self.cancel, &mut self.work);
        if drawing.is_ok() {
            let cost = prepared.cost();
            if cost <= MAX_CACHE_BYTES - self.cache_bytes {
                self.cache_bytes += cost;
                self.prepared.insert(key, Box::new(prepared));
            }
        }
        drawing
    }
}

fn selector(color: rgb::Color, id: GlyphId, em: (f32, f32)) -> Glyph {
    Glyph {
        id: id.to_u32(),
        em,
        color: [color.red(), color.green(), color.blue()].map(|channel| f32::from(channel) / 255.0),
    }
}

pub(super) fn render(
    data: &[u8],
    color: rgb::Color,
    id: GlyphId,
    em: (f32, f32),
    surface: &mut Surface<'_>,
) -> Option<()> {
    let glyph = selector(color, id, em);
    let drawing = GLYPHS.with_borrow_mut(|slot| slot.as_mut()?.convert(data, glyph))?;
    if let Err(error) = vector::draw_svg_glyph(surface, &drawing) {
        GLYPHS.with_borrow_mut(|slot| {
            if let Some(state) = slot {
                state.error = Some(error);
            }
        });
        return None;
    }
    Some(())
}

fn charge(bytes: &mut usize, amount: usize) -> Result<(), Error> {
    *bytes = bytes.checked_sub(amount).ok_or_else(|| {
        Error::new(
            ErrorCode::LimitExceeded,
            "the OpenType SVG glyphs exceed the render's byte budget",
        )
    })?;
    Ok(())
}

fn decode<'a>(
    data: &'a [u8],
    bytes: &mut usize,
    cancel: &CancelToken,
) -> Result<Cow<'a, [u8]>, Error> {
    cancel.check()?;
    charge(bytes, data.len())?;
    if !data.starts_with(&gzip::MAGIC) {
        return Ok(Cow::Borrowed(data));
    }
    gzip::decode(data, bytes, cancel).map(Cow::Owned)
}

#[cfg(test)]
mod tests;
