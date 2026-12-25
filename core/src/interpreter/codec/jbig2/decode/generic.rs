//! Generic regions (T.88 6.2): bitmaps coded pixel by pixel with the arithmetic decoder and
//! a context template, or with MMR.

mod context_gatherer;
mod header;

pub(crate) use context_gatherer::ContextGatherer;
use header::TEMPLATE0_DEFAULT;
pub(crate) use header::{
    GenericRegionHeader, GenericTemplatePixels, parse, parse_adaptive_template_pixels,
};

use super::{AdaptiveTemplatePixel, RegionBitmap, Template};
use crate::interpreter::codec::ccitt::{self, fill_short};
use crate::interpreter::codec::jbig2::DecodeState;
use crate::interpreter::codec::jbig2::bitmap::{Bitmap, WORD_BITS, WORD_BYTES, Word};
use crate::interpreter::codec::jbig2::error::{ParseError, Result, bail};
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

pub(crate) fn decode(
    header: &GenericRegionHeader<'_>,
    ctx: &mut DecodeState,
) -> Result<RegionBitmap> {
    let mut bitmap = Bitmap::new_with(
        header.region_info.width,
        header.region_info.height,
        header.region_info.x_location,
        header.region_info.y_location,
        false,
        &mut ctx.budget,
    )?;

    decode_into(header, &mut bitmap, ctx)?;

    Ok(RegionBitmap {
        bitmap,
        combination_operator: header.region_info.combination_operator,
    })
}

pub(crate) fn decode_into(
    header: &GenericRegionHeader<'_>,
    bitmap: &mut Bitmap,
    ctx: &mut DecodeState,
) -> Result<()> {
    let data = header.data;

    if header.mmr {
        let _ = decode_bitmap_mmr(bitmap, data);
    } else {
        let mut decoder = ArithmeticDecoder::new(data);
        ctx.contexts.clear();
        ctx.contexts.resize(
            1 << header.template.context_bits(),
            ArithmeticDecoderContext::default(),
        );

        match &header.adaptive_template_pixels {
            GenericTemplatePixels::Regular(at_pixels) => decode_bitmap_arithmetic_coding(
                bitmap,
                &mut decoder,
                &mut ctx.contexts,
                header.template,
                header.tpgdon,
                at_pixels,
            )?,
            GenericTemplatePixels::Extended(at_pixels) => decode_bitmap_extended_template(
                bitmap,
                &mut decoder,
                &mut ctx.contexts,
                header.tpgdon,
                at_pixels,
            )?,
        }
    }

    Ok(())
}

/// Decode MMR-coded rows into `bitmap` and return the number of bytes used, or the length
/// of `data` if the data is damaged; the rows decoded until then are kept.
pub(crate) fn decode_bitmap_mmr(bitmap: &mut Bitmap, data: &[u8]) -> usize {
    if bitmap.height == 0 {
        return 0;
    }

    struct BitmapDecoder<'a> {
        bitmap: &'a mut Bitmap,
        y: u32,
    }

    impl ccitt::Decoder for BitmapDecoder<'_> {
        #[inline]
        fn push_row(&mut self, changes: &[u32]) {
            let stride = self.bitmap.stride as usize;
            let row_start = self.y as usize * stride;
            let row = &mut self.bitmap.data[row_start..row_start + stride];

            for span in changes.chunks(2) {
                let start = span[0];
                let end = span.get(1).copied().unwrap_or(self.bitmap.width);
                let first_word = (start / WORD_BITS) as usize;
                let last_word = ((end - 1) / WORD_BITS) as usize;
                let first_mask = Word::MAX >> (start % WORD_BITS);
                let end_bit = end % WORD_BITS;
                let last_mask = if end_bit == 0 {
                    Word::MAX
                } else {
                    Word::MAX << (WORD_BITS - end_bit)
                };

                if first_word == last_word {
                    row[first_word] |= first_mask & last_mask;
                } else {
                    row[first_word] |= first_mask;
                    fill_short(&mut row[first_word + 1..last_word], Word::MAX);
                    row[last_word] |= last_mask;
                }
            }

            self.y += 1;
        }
    }

    let width = bitmap.width;
    let height = bitmap.height;
    let mut decoder = BitmapDecoder { bitmap, y: 0 };

    let settings = ccitt::DecodeSettings {
        columns: width,
        rows: height,
        // EOFB is optional when the data length is known.
        end_of_block: true,
        end_of_line: false,
        rows_are_byte_aligned: false,
        encoding: ccitt::EncodingMode::Group4,
    };

    ccitt::decode(data, &mut decoder, &settings).unwrap_or(data.len())
}

// Generics produced much slower code here than this macro.
macro_rules! decode_loop {
    ($bitmap:expr, $decoder:expr, $contexts:expr, $ctx_gatherer:expr,
     $tpgdon:expr, $sltp_context:expr, $gather:expr) => {{
        let bitmap: &mut Bitmap = $bitmap;
        let decoder: &mut ArithmeticDecoder<'_> = $decoder;
        let contexts: &mut [ArithmeticDecoderContext] = $contexts;
        let ctx_gatherer: &mut ContextGatherer<'_> = $ctx_gatherer;
        let width = bitmap.width;
        let height = bitmap.height;

        let mut ltp = false;

        for y in 0..height {
            if decoder.is_exhausted() {
                bail!(ParseError::UnexpectedEof);
            }

            if $tpgdon {
                let sltp = decoder.read_bit(&mut contexts[$sltp_context as usize]);
                ltp = ltp != (sltp != 0);
            }

            if ltp {
                if y > 0 {
                    let stride = bitmap.stride as usize;
                    let src = (y as usize - 1) * stride;
                    bitmap
                        .data
                        .copy_within(src..src + stride, y as usize * stride);
                }
            } else {
                decoder.count_decisions(width);
                ctx_gatherer.start_row(bitmap, y);

                for x in 0..width {
                    ctx_gatherer.maybe_reload_buffers(bitmap, x);
                    let context_bits = ($gather)(ctx_gatherer, bitmap, x) as usize;
                    let pixel = decoder.read_bit(&mut contexts[context_bits]);
                    let value = pixel as u8;

                    if value != 0 {
                        bitmap.set_pixel(x, y, value);
                        ctx_gatherer.update_current_row(x, value);
                    }
                }
            }
        }
    }};
}

impl Bitmap {
    #[inline(always)]
    fn get_row_byte(&self, row: u32, byte_idx: usize) -> u32 {
        let word_idx = byte_idx / WORD_BYTES as usize;
        let shift = (WORD_BYTES as usize - 1 - byte_idx % WORD_BYTES as usize) * u8::BITS as usize;
        ((self.data[row as usize * self.stride as usize + word_idx] >> shift) & 0xff) as u8 as u32
    }

    #[inline(always)]
    fn set_row_byte(&mut self, row: u32, byte_idx: usize, value: u8) {
        let word_idx = byte_idx / WORD_BYTES as usize;
        let shift = (WORD_BYTES as usize - 1 - byte_idx % WORD_BYTES as usize) * u8::BITS as usize;
        let idx = row as usize * self.stride as usize + word_idx;
        let mask = Word::from(0xff_u8) << shift;
        self.data[idx] = (self.data[idx] & !mask) | ((value as Word) << shift);
    }
}

macro_rules! decode_default_template_fast_loop {
    (
        $bitmap:expr,
        $decoder:expr,
        $contexts:expr,
        $tpgdon:expr,
        $sltp_context:expr,
        $params:expr
    ) => {{
        const BYTE_BITS: u32 = u8::BITS;
        let stride = $bitmap.stride as usize;
        let mut ltp = false;

        let full_bytes = (($bitmap.width - 1) / BYTE_BITS) as usize;
        let last_byte_bits = (($bitmap.width - 1) & (BYTE_BITS - 1)) + 1;

        for y in 0..$bitmap.height {
            if $decoder.is_exhausted() {
                bail!(ParseError::UnexpectedEof);
            }

            if $tpgdon {
                let sltp = $decoder.read_bit(&mut $contexts[$sltp_context as usize]);
                ltp = ltp != (sltp != 0);
            }

            if ltp {
                if y > 0 {
                    let src = (y as usize - 1) * stride;
                    $bitmap
                        .data
                        .copy_within(src..src + stride, y as usize * stride);
                }

                continue;
            }

            $decoder.count_decisions($bitmap.width);

            let has_prev2 = y >= 2;
            let has_prev1 = y >= 1;
            let mut val_prev2 = if has_prev2 {
                $bitmap.get_row_byte(y - 2, 0) << ($params).prev2_initial_shift
            } else {
                0
            };
            let mut val_prev1 = if has_prev1 {
                $bitmap.get_row_byte(y - 1, 0)
            } else {
                0
            };
            let mut context = (val_prev2 & ($params).prev2_initial_mask)
                | ((val_prev1 >> ($params).prev1_shift) & ($params).prev1_initial_mask);

            let mut byte_idx = 0;
            while byte_idx < full_bytes {
                if byte_idx % WORD_BYTES as usize == 0 && byte_idx + WORD_BYTES as usize <= full_bytes {
                    let word = y as usize * stride + byte_idx / WORD_BYTES as usize;
                    let state = $contexts[context as usize];
                    let fill = if state.mps() == 1 { Word::MAX } else { 0 };
                    let uniform = |row: usize| {
                        if y as usize >= row {
                            let start = word - row * stride;
                            $bitmap.data[start] == fill && $bitmap.data[start + 1] == fill
                        } else {
                            fill == 0
                        }
                    };
                    if context == fill & ($params).full_context
                        && uniform(1)
                        && (($params).prev2_next_mask == 0 || uniform(2))
                        && $decoder.decode_mps_run(state, WORD_BITS)
                    {
                        $bitmap.data[word] = fill;
                        val_prev1 = fill;
                        val_prev2 = fill << ($params).prev2_initial_shift;
                        byte_idx += WORD_BYTES as usize;
                        continue;
                    }
                }

                val_prev2 = if has_prev2 {
                    (val_prev2 << BYTE_BITS)
                        | ($bitmap.get_row_byte(y - 2, byte_idx + 1)
                            << ($params).prev2_initial_shift)
                } else {
                    0
                };
                val_prev1 = if has_prev1 {
                    (val_prev1 << BYTE_BITS) | $bitmap.get_row_byte(y - 1, byte_idx + 1)
                } else {
                    0
                };

                // A uniform context plus 8 MPS decodes without renormalization yields 8 pixels of that color.
                let prev2_mask = ($params).prev2_next_mask * 0xff;
                let prev1_mask = ($params).prev1_next_mask * 0xff;
                let incoming_prev2 = val_prev2 & prev2_mask;
                let incoming_prev1 = (val_prev1 >> ($params).prev1_shift) & prev1_mask;
                let uniform_color = if context == 0 && incoming_prev2 == 0 && incoming_prev1 == 0 {
                    Some(0)
                } else if context == ($params).full_context
                    && incoming_prev2 == prev2_mask
                    && incoming_prev1 == prev1_mask
                {
                    Some(1)
                } else {
                    None
                };

                if let Some(color) = uniform_color {
                    let state = $contexts[context as usize];

                    if state.mps() == color && $decoder.decode_mps_run(state, BYTE_BITS) {
                        $bitmap.set_row_byte(y, byte_idx, if color == 1 { 0xff } else { 0 });
                        byte_idx += 1;
                        continue;
                    }
                }

                let mut byte = 0;

                for bit in (0..BYTE_BITS).rev() {
                    let pixel = $decoder.read_bit(&mut $contexts[context as usize]);
                    byte |= (pixel as u8) << bit;
                    context = ((context & ($params).shift_mask) << 1)
                        | pixel
                        | ((val_prev2 >> bit) & ($params).prev2_next_mask)
                        | ((val_prev1 >> (bit + ($params).prev1_shift))
                            & ($params).prev1_next_mask);
                }

                $bitmap.set_row_byte(y, byte_idx, byte);
                byte_idx += 1;
            }

            val_prev2 <<= BYTE_BITS;
            val_prev1 <<= BYTE_BITS;
            let mut byte = 0;
            for k in 0..last_byte_bits {
                let pixel = $decoder.read_bit(&mut $contexts[context as usize]);
                byte |= (pixel as u8) << (u8::BITS - 1 - k);
                context = ((context & ($params).shift_mask) << 1)
                    | pixel
                    | ((val_prev2 >> (u8::BITS - 1 - k)) & ($params).prev2_next_mask)
                    | ((val_prev1 >> (u8::BITS - 1 + ($params).prev1_shift - k))
                        & ($params).prev1_next_mask);
            }
            $bitmap.set_row_byte(y, full_bytes, byte);
        }
    }};
}

pub(crate) fn decode_bitmap_arithmetic_coding(
    bitmap: &mut Bitmap,
    decoder: &mut ArithmeticDecoder<'_>,
    contexts: &mut [ArithmeticDecoderContext],
    template: Template,
    tpgdon: bool,
    adaptive_template_pixels: &[AdaptiveTemplatePixel; 4],
) -> Result<()> {
    if bitmap.width == 0 || bitmap.height == 0 {
        return Ok(());
    }

    let mut ctx_gatherer = ContextGatherer::new(template, adaptive_template_pixels);
    let sltp_context = sltp_context(template);

    if ctx_gatherer.use_default_at {
        match template {
            Template::Template0 => decode_default_template_fast_loop!(
                bitmap,
                decoder,
                contexts,
                tpgdon,
                sltp_context,
                DEFAULT_TEMPLATE0_FAST_PARAMS
            ),
            Template::Template1 => decode_default_template_fast_loop!(
                bitmap,
                decoder,
                contexts,
                tpgdon,
                sltp_context,
                DEFAULT_TEMPLATE1_FAST_PARAMS
            ),
            Template::Template2 => decode_default_template_fast_loop!(
                bitmap,
                decoder,
                contexts,
                tpgdon,
                sltp_context,
                DEFAULT_TEMPLATE2_FAST_PARAMS
            ),
            Template::Template3 => decode_default_template_fast_loop!(
                bitmap,
                decoder,
                contexts,
                tpgdon,
                sltp_context,
                DEFAULT_TEMPLATE3_FAST_PARAMS
            ),
        }
    } else {
        match template {
            Template::Template0 => decode_loop!(
                bitmap,
                decoder,
                contexts,
                &mut ctx_gatherer,
                tpgdon,
                sltp_context,
                ContextGatherer::gather_template0_custom
            ),
            Template::Template1 => decode_loop!(
                bitmap,
                decoder,
                contexts,
                &mut ctx_gatherer,
                tpgdon,
                sltp_context,
                ContextGatherer::gather_template1_custom
            ),
            Template::Template2 => decode_loop!(
                bitmap,
                decoder,
                contexts,
                &mut ctx_gatherer,
                tpgdon,
                sltp_context,
                ContextGatherer::gather_template2_custom
            ),
            Template::Template3 => decode_loop!(
                bitmap,
                decoder,
                contexts,
                &mut ctx_gatherer,
                tpgdon,
                sltp_context,
                ContextGatherer::gather_template3_custom
            ),
        }
    }

    Ok(())
}

fn sltp_context(template: Template) -> u16 {
    match template {
        Template::Template0 => 0b1001101100100101,
        Template::Template1 => 0b0011110010101,
        Template::Template2 => 0b0011100101,
        Template::Template3 => 0b0110010101,
    }
}

// Template 0's context bits for the nominal A1-A12, so the SLTP context matches.
const EXTENDED_TEMPLATE_BITS: [u32; 12] = [1, 13, 9, 14, 12, 5, 2, 3, 11, 4, 15, 10];

fn decode_bitmap_extended_template(
    bitmap: &mut Bitmap,
    decoder: &mut ArithmeticDecoder<'_>,
    contexts: &mut [ArithmeticDecoderContext],
    tpgdon: bool,
    at_pixels: &[AdaptiveTemplatePixel; 12],
) -> Result<()> {
    let default_at_pixels = TEMPLATE0_DEFAULT.map(|(x, y)| AdaptiveTemplatePixel { x, y });
    let mut ctx_gatherer = ContextGatherer::new(Template::Template0, &default_at_pixels);

    let gather = |gatherer: &mut ContextGatherer<'_>, bitmap: &Bitmap, x: u32| {
        let y = gatherer.cur_y;
        let pixel = |dx: i32, dy: i32, bit: u32| {
            let value = bitmap.get_pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32);
            (value as u16) << bit
        };

        let mut context = pixel(-1, 0, 0) | pixel(1, -1, 6) | pixel(0, -1, 7) | pixel(-1, -1, 8);
        for (at, bit) in at_pixels.iter().zip(EXTENDED_TEMPLATE_BITS) {
            context |= pixel(at.x as i32, at.y as i32, bit);
        }

        context
    };

    decode_loop!(
        bitmap,
        decoder,
        contexts,
        &mut ctx_gatherer,
        tpgdon,
        sltp_context(Template::Template0),
        gather
    );

    Ok(())
}

#[derive(Clone, Copy)]
struct DefaultTemplateFastParams {
    prev2_initial_shift: u32,
    prev2_initial_mask: u32,
    prev1_shift: u32,
    prev1_initial_mask: u32,
    shift_mask: u32,
    prev2_next_mask: u32,
    prev1_next_mask: u32,
    full_context: u32,
}

const DEFAULT_TEMPLATE0_FAST_PARAMS: DefaultTemplateFastParams = DefaultTemplateFastParams {
    prev2_initial_shift: 6,
    prev2_initial_mask: 0xf800,
    prev1_shift: 0,
    prev1_initial_mask: 0x07f0,
    shift_mask: 0x7bf7,
    prev2_next_mask: 0x0800,
    prev1_next_mask: 0x0010,
    full_context: 0xffff,
};

const DEFAULT_TEMPLATE1_FAST_PARAMS: DefaultTemplateFastParams = DefaultTemplateFastParams {
    prev2_initial_shift: 4,
    prev2_initial_mask: 0x1e00,
    prev1_shift: 1,
    prev1_initial_mask: 0x01f8,
    shift_mask: 0x0efb,
    prev2_next_mask: 0x0200,
    prev1_next_mask: 0x0008,
    full_context: 0x1fff,
};

const DEFAULT_TEMPLATE2_FAST_PARAMS: DefaultTemplateFastParams = DefaultTemplateFastParams {
    prev2_initial_shift: 1,
    prev2_initial_mask: 0x0380,
    prev1_shift: 3,
    prev1_initial_mask: 0x007c,
    shift_mask: 0x01bd,
    prev2_next_mask: 0x0080,
    prev1_next_mask: 0x0004,
    full_context: 0x03ff,
};

const DEFAULT_TEMPLATE3_FAST_PARAMS: DefaultTemplateFastParams = DefaultTemplateFastParams {
    prev2_initial_shift: 0,
    prev2_initial_mask: 0x0000,
    prev1_shift: 1,
    prev1_initial_mask: 0x03f0,
    shift_mask: 0x01f7,
    prev2_next_mask: 0x0000,
    prev1_next_mask: 0x0010,
    full_context: 0x03ff,
};
