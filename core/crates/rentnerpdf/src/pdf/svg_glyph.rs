//! Runs krilla's SVG glyph callback through the engine's bounded SVG converter.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::ops::Range;

use flate2::bufread::MultiGzDecoder;
use krilla::color::rgb;
use krilla::surface::Surface;
use krilla::text::GlyphId;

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
    // The pinned krilla calls the hook synchronously on the render thread.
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
        let sources = fonts.svg_glyph_sources();
        if sources.is_empty() {
            return None;
        }
        let state = State {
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
        };
        Some(Self(GLYPHS.replace(Some(state))))
    }

    /// The callback returns `None` for fallback. Report a hard error after
    /// krilla returns, because its callback has no `Result` variant.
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
    prepared: HashMap<(usize, usize), PreparedGlyph>,
    cache_bytes: usize,
    error: Option<Error>,
}

impl State {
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
            if data.starts_with(&[0x1f, 0x8b]) {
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
                self.prepared.insert(key, prepared);
            }
        }
        drawing
    }
}

pub(super) fn render(
    data: &[u8],
    color: rgb::Color,
    id: GlyphId,
    em: (f32, f32),
    surface: &mut Surface<'_>,
) -> Option<()> {
    let glyph = Glyph {
        id: id.to_u32(),
        em,
        color: [color.red(), color.green(), color.blue()].map(|channel| f32::from(channel) / 255.0),
    };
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
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Ok(Cow::Borrowed(data));
    }
    let mut decoder = MultiGzDecoder::new(data);
    let mut decoded = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        cancel.check()?;
        let size = chunk.len().min(bytes.saturating_add(1));
        let count = decoder.read(&mut chunk[..size]).map_err(|_| {
            Error::new(
                ErrorCode::UnsupportedImage,
                "the OpenType SVG glyph has invalid gzip data",
            )
        })?;
        if count == 0 {
            return Ok(Cow::Owned(decoded));
        }
        charge(bytes, count)?;
        decoded.extend_from_slice(&chunk[..count]);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test code asserts invariants")]

    use std::io::Write;

    use flate2::{Compression, write::GzEncoder};

    use super::*;

    #[test]
    fn glyphs_share_a_prepared_slice_with_distinct_colors_and_full_charges()
    -> Result<(), Box<dyn std::error::Error>> {
        let markup = b"<svg xmlns='http://www.w3.org/2000/svg'><path id='glyph1' fill='currentColor' d='M0 0h8v8Z'/><path id='glyph2' fill='currentColor' d='M10 10h8v8Z'/></svg>";
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(markup)?;
        let encoded = encoder.finish()?;
        let charge = encoded.len() + markup.len();
        let initial_elements = 64;
        let pointers = encoded.as_ptr_range();
        let mut state = State {
            sources: std::iter::once(pointers.start.addr()..pointers.end.addr()).collect(),
            limits: Limits::default(),
            cancel: CancelToken::new(),
            bytes: 2 * charge,
            work: GlyphBudget {
                elements: initial_elements,
                pixels: 0,
            },
            prepared: HashMap::new(),
            cache_bytes: 0,
            error: None,
        };
        let fills = [(1, [1.0, 0.0, 0.0]), (2, [0.0, 0.0, 1.0])];
        for (id, color) in fills {
            let glyph = Glyph {
                id,
                em: (100.0, 100.0),
                color,
            };
            let drawing = state
                .convert(&encoded, glyph)
                .ok_or("missing glyph drawing")?;
            let fill = drawing.ops.iter().find_map(|op| match op {
                crate::display::VectorOp::Path(path) => path.fill.as_ref(),
                _ => None,
            });
            assert_eq!(
                fill.map(|fill| &fill.paint),
                Some(&crate::display::Paint::Color(color))
            );
            assert_eq!(state.prepared.len(), 1);
        }
        assert_eq!(state.bytes, 0);
        assert_eq!(state.work.elements, initial_elements - 6);
        Ok(())
    }

    #[test]
    fn opentype_svg_bounds_encoded_and_decoded_bytes() {
        let markup = b"<svg xmlns='http://www.w3.org/2000/svg'><g id='glyph1'/></svg>";
        let cancel = CancelToken::new();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(markup).expect("encode SVG");
        let gzip = encoder.finish().expect("gzip");

        let mut remaining = gzip.len() + markup.len();
        assert_eq!(
            decode(&gzip, &mut remaining, &cancel)
                .expect("decode gzip")
                .as_ref(),
            markup
        );
        assert_eq!(remaining, 0);

        for (encoded, mut allowed) in [
            (markup.as_slice(), markup.len() - 1),
            (gzip.as_slice(), gzip.len() - 1),
            (gzip.as_slice(), gzip.len() + markup.len() - 1),
        ] {
            let error = decode(encoded, &mut allowed, &cancel).expect_err("byte limit");
            assert_eq!(error.code(), ErrorCode::LimitExceeded);
        }
        let mut remaining = gzip.len() + markup.len();
        let truncated = &gzip[..gzip.len() - 1];
        let error = decode(truncated, &mut remaining, &cancel).expect_err("truncated gzip");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
    }
}
