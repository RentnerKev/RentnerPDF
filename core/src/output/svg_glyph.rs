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
mod tests {
    #![allow(clippy::expect_used, reason = "test code asserts invariants")]

    use super::*;

    // zlib-compressed "<svg>" with FTEXT, extra, name, comment and FHCRC.
    const GZIP_OPEN_TAG: &[u8] =
        b"\x1f\x8b\x08\x1f\0\0\0\0\x02\xff\x05\0XY\x01\0\x07glyph.svg\0glyph member\0\
          \x22\x2d\xb3\x29\x2e\x4b\xb7\x03\0\xc1\x59\xd8\x60\x05\0\0\0";

    const GZIP_EMPTY: &[u8] = b"\x1f\x8b\x08\0\0\0\0\0\x02\xff\x03\0\0\0\0\0\0\0\0\0";
    const GZIP_CLOSE_TAG: &[u8] =
        b"\x1f\x8b\x08\0\0\0\0\0\x02\xff\xb3\xd1\x2f\x2e\x4b\xb7\x03\0\xfb\x25\xc0\x43\x06\0\0\0";

    #[test]
    fn glyphs_share_a_prepared_slice_with_distinct_colors_and_full_charges()
    -> Result<(), Box<dyn std::error::Error>> {
        let markup = concat!(
            "<svg xmlns='http://www.w3.org/2000/sv&#103;'>",
            "<style>.café { fill: red }</style>",
            "<style><![CDATA[]]><![CDATA[.café { fill: /* comment */ currentColor !important }]]></style>",
            "<path id='glyph1' class='café' aria-label='' d='M0 0h8v8Z'/>",
            "<path id='gly&#112;h2' class='café' d='M10 10h8v8Z'/></svg>",
        )
        .as_bytes();
        let encoded = gzip::stored_fixture(markup);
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
        assert_eq!(state.work.elements, initial_elements - 2 * (5 + 2));
        Ok(())
    }

    #[test]
    fn opentype_svg_bounds_encoded_and_decoded_bytes() {
        let markup = b"<svg xmlns='http://www.w3.org/2000/svg'><g id='glyph1'/></svg>";
        let cancel = CancelToken::new();
        let gzip = gzip::stored_fixture(markup);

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

    #[test]
    fn opentype_svg_decodes_concatenated_members_with_optional_headers() {
        let data = [GZIP_OPEN_TAG, GZIP_EMPTY, GZIP_CLOSE_TAG].concat();
        let markup = b"<svg></svg>";
        let mut budget = data.len() + markup.len();
        let decoded = decode(&data, &mut budget, &CancelToken::new()).expect("valid gzip members");
        assert_eq!(decoded.as_ref(), markup);
        assert_eq!(budget, 0);
    }

    #[test]
    fn opentype_svg_charges_gzip_output_across_chunks() {
        let markup = vec![b'x'; 40 * 1024];
        let data = gzip::stored_fixture(&markup);
        let cancel = CancelToken::new();
        let mut budget = data.len() + markup.len();
        let decoded = decode(&data, &mut budget, &cancel).expect("gzip larger than one window");
        assert_eq!(decoded.as_ref(), markup);
        assert_eq!(budget, 0);

        let mut budget = data.len() + markup.len() - 1;
        let error = decode(&data, &mut budget, &cancel).expect_err("byte limit");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
    }

    #[test]
    fn opentype_svg_rejects_invalid_gzip_framing() {
        let cancel = CancelToken::new();
        let invalid = |data: &[u8]| {
            let mut budget = data.len() + 16;
            let error = decode(data, &mut budget, &cancel).expect_err("invalid gzip framing");
            assert_eq!(error.code(), ErrorCode::UnsupportedImage);
        };
        let crc = GZIP_OPEN_TAG.len() - 8;
        let size = GZIP_OPEN_TAG.len() - 4;
        for (index, mask) in [(2, 1), (3, 0x20), (10, 0x80), (40, 1), (crc, 1), (size, 1)] {
            let mut data = GZIP_OPEN_TAG.to_vec();
            data[index] ^= mask;
            invalid(&data);
        }
        for len in 2..GZIP_OPEN_TAG.len() {
            invalid(&GZIP_OPEN_TAG[..len]);
        }
        invalid(&[GZIP_OPEN_TAG, GZIP_EMPTY, &[0]].concat());
    }

    #[test]
    fn opentype_svg_preserves_the_gzip_text_field_limit() {
        let mut data = GZIP_EMPTY[..10].to_vec();
        data[3] = 0x10; // FCOMMENT
        data.extend(std::iter::repeat_n(b'a', usize::from(u16::MAX)));
        let end = data.len();
        data.push(0);
        data.extend_from_slice(&GZIP_EMPTY[10..]);
        let cancel = CancelToken::new();
        let mut budget = data.len();
        let decoded = decode(&data, &mut budget, &cancel).expect("comment at the limit");
        assert!(decoded.is_empty());
        assert_eq!(budget, 0);

        data.insert(end, b'a');
        let mut budget = data.len();
        let error = decode(&data, &mut budget, &cancel).expect_err("comment exceeds the limit");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
    }

    #[test]
    fn opentype_svg_honors_cancellation_before_charging_gzip() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let mut budget = GZIP_OPEN_TAG.len();
        let error = decode(GZIP_OPEN_TAG, &mut budget, &cancel).expect_err("cancelled render");
        assert_eq!(error.code(), ErrorCode::Aborted);
        assert_eq!(budget, GZIP_OPEN_TAG.len());
    }
}
