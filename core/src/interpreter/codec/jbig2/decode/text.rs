//! Text regions (T.88 6.4): symbols from symbol dictionaries placed in strips, with
//! optional refinement of each placed symbol.
//!
//! The [work limits](crate::interpreter::codec::jbig2::work) bound a region: its coded data pays for the
//! instances it declares, and its area pays for the pixels they draw and refine.

mod contexts;
mod header;

use std::sync::Arc;

pub(crate) use contexts::{DecodeContext, TextRegionContexts};
pub(crate) use header::{
    ReferenceCorner, TextRegionFlags, TextRegionHeader, TextRegionHuffmanFlags, parse,
};

use super::RegionBitmap;
use crate::interpreter::codec::jbig2::DecodeState;
use crate::interpreter::codec::jbig2::bitmap::Bitmap;
use crate::interpreter::codec::jbig2::error::{
    OverflowError, ParseError, Result, SymbolError, bail,
};
use crate::interpreter::codec::jbig2::huffman_table::HuffmanTable;
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::jbig2::reader::Reader;
use crate::interpreter::codec::jbig2::work::{InstanceAllowance, PixelAllowance};
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

pub(crate) fn decode(
    header: &TextRegionHeader<'_>,
    symbols: &[&Arc<Bitmap>],
    referred_tables: &[HuffmanTable],
    scratch: &mut DecodeState,
) -> Result<RegionBitmap> {
    let mut bitmap = Bitmap::new_with(
        header.region_info.width,
        header.region_info.height,
        header.region_info.x_location,
        header.region_info.y_location,
        header.flags.default_pixel,
        &mut scratch.budget,
    )?;

    decode_into(header, symbols, referred_tables, &mut bitmap, scratch)?;

    Ok(RegionBitmap {
        bitmap,
        combination_operator: header.region_info.combination_operator,
    })
}

pub(crate) fn decode_into(
    header: &TextRegionHeader<'_>,
    symbols: &[&Arc<Bitmap>],
    referred_tables: &[HuffmanTable],
    bitmap: &mut Bitmap,
    scratch: &mut DecodeState,
) -> Result<()> {
    let num_gr_contexts = 1 << header.flags.refinement_template.context_bits();
    scratch.contexts.clear();
    scratch
        .contexts
        .resize(num_gr_contexts, ArithmeticDecoderContext::default());

    let mut instances = InstanceAllowance::for_data(header.data);

    if header.flags.use_huffman {
        let mut reader = Reader::new(header.data);
        let ctx = DecodeContext::new_huffman(
            &mut reader,
            header,
            referred_tables,
            &mut scratch.contexts,
        )?;
        decode_with(
            ctx,
            SymbolBitmaps::new(symbols, &[]),
            header,
            bitmap,
            &mut instances,
            &mut scratch.budget,
        )?;
    } else {
        let mut decoder = ArithmeticDecoder::new(header.data);

        let num_symbols = symbols.len() as u32;
        let symbol_code_length = 32 - num_symbols.saturating_sub(1).leading_zeros();
        let mut contexts = TextRegionContexts::new(symbol_code_length);

        let ctx = DecodeContext::new_arithmetic(&mut decoder, &mut contexts, &mut scratch.contexts);
        decode_with(
            ctx,
            SymbolBitmaps::new(symbols, &[]),
            header,
            bitmap,
            &mut instances,
            &mut scratch.budget,
        )?;
    }

    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct SymbolBitmaps<'a> {
    first: &'a [&'a Arc<Bitmap>],
    second: &'a [Arc<Bitmap>],
}

impl<'a> SymbolBitmaps<'a> {
    pub(crate) fn new(first: &'a [&'a Arc<Bitmap>], second: &'a [Arc<Bitmap>]) -> Self {
        Self { first, second }
    }

    fn get(self, index: usize) -> Option<&'a Bitmap> {
        let bitmap = match self.first.get(index) {
            Some(bitmap) => bitmap,
            None => self.second.get(index - self.first.len())?,
        };

        Some(bitmap)
    }
}

pub(crate) fn decode_with(
    mut ctx: DecodeContext<'_, '_>,
    symbols: SymbolBitmaps<'_>,
    header: &TextRegionHeader<'_>,
    region: &mut Bitmap,
    instances: &mut InstanceAllowance,
    budget: &mut MemoryBudget,
) -> Result<()> {
    instances.take(header.num_instances)?;
    let mut pixels = PixelAllowance::for_region(
        region.width,
        region.height,
        SymbolError::TooManyInstancePixels,
    );
    let strip_size = header.strip_size();

    let mut strip_t = ctx
        .read_strip_delta_t(strip_size)?
        .checked_neg()
        .ok_or(OverflowError::PlacementCoordinate)?;
    let mut first_s: i32 = 0;
    let mut instance_count = 0;

    while instance_count < header.num_instances {
        let delta_t = ctx.read_strip_delta_t(strip_size)?;
        strip_t = strip_t
            .checked_add(delta_t)
            .ok_or(OverflowError::PlacementCoordinate)?;

        let mut first_symbol_in_strip = true;
        let mut current_s = 0;

        loop {
            if ctx.is_exhausted() {
                bail!(ParseError::UnexpectedEof);
            }

            if first_symbol_in_strip {
                let delta_first_s = ctx.read_first_s()?;
                first_s = first_s
                    .checked_add(delta_first_s)
                    .ok_or(OverflowError::PlacementCoordinate)?;
                current_s = first_s;
                first_symbol_in_strip = false;
            } else if instance_count == header.num_instances {
                // The end of the strip is read but not checked: it still consumes the
                // data that following reads of a shared decoder see.
                let _ = ctx.read_delta_s();

                break;
            } else {
                let Some(delta_s) = ctx.read_delta_s()? else {
                    break;
                };

                current_s = current_s
                    .checked_add(delta_s)
                    .and_then(|v| v.checked_add(header.flags.delta_s_offset as i32))
                    .ok_or(OverflowError::PlacementCoordinate)?;
            }

            let current_t = ctx.read_symbol_t(strip_size, header.flags.log_strip_size)?;
            let symbol_t = strip_t
                .checked_add(current_t)
                .ok_or(OverflowError::PlacementCoordinate)?;

            let symbol_id = ctx.read_symbol_id()?;

            let symbol_bitmap = decode_symbol_instance_bitmap(
                &mut ctx,
                symbols,
                header,
                symbol_id,
                &mut pixels,
                budget,
            )?;

            let symbol_bitmap_ref: &Bitmap = match &symbol_bitmap {
                SymbolBitmap::Reference(idx) => match symbols.get(*idx) {
                    Some(bitmap) => bitmap,
                    None => {
                        instance_count += 1;
                        continue;
                    }
                },
                SymbolBitmap::Owned(bitmap) => bitmap,
            };
            let symbol_width = symbol_bitmap_ref.width as i32;
            let symbol_height = symbol_bitmap_ref.height as i32;

            if !header.flags.transposed
                && (header.flags.reference_corner == ReferenceCorner::TopRight
                    || header.flags.reference_corner == ReferenceCorner::BottomRight)
            {
                current_s = current_s
                    .checked_add(symbol_width - 1)
                    .ok_or(OverflowError::PlacementCoordinate)?;
            } else if header.flags.transposed
                && (header.flags.reference_corner == ReferenceCorner::BottomLeft
                    || header.flags.reference_corner == ReferenceCorner::BottomRight)
            {
                current_s = current_s
                    .checked_add(symbol_height - 1)
                    .ok_or(OverflowError::PlacementCoordinate)?;
            }

            let symbol_s = current_s;

            let start = |end: i32, size: i32| {
                end.checked_sub(size - 1)
                    .ok_or(OverflowError::PlacementCoordinate)
            };
            let (x, y) = if !header.flags.transposed {
                match header.flags.reference_corner {
                    ReferenceCorner::TopLeft => (symbol_s, symbol_t),
                    ReferenceCorner::TopRight => (start(symbol_s, symbol_width)?, symbol_t),
                    ReferenceCorner::BottomLeft => (symbol_s, start(symbol_t, symbol_height)?),
                    ReferenceCorner::BottomRight => (
                        start(symbol_s, symbol_width)?,
                        start(symbol_t, symbol_height)?,
                    ),
                }
            } else {
                match header.flags.reference_corner {
                    ReferenceCorner::TopLeft => (symbol_t, symbol_s),
                    ReferenceCorner::TopRight => (start(symbol_t, symbol_width)?, symbol_s),
                    ReferenceCorner::BottomLeft => (symbol_t, start(symbol_s, symbol_height)?),
                    ReferenceCorner::BottomRight => (
                        start(symbol_t, symbol_width)?,
                        start(symbol_s, symbol_height)?,
                    ),
                }
            };

            pixels.take_visible(
                region,
                x.into(),
                y.into(),
                symbol_bitmap_ref.width,
                symbol_bitmap_ref.height,
            )?;
            region.combine(symbol_bitmap_ref, x, y, header.flags.combination_operator);

            if let SymbolBitmap::Owned(bitmap) = &symbol_bitmap {
                budget.release(bitmap.memory_size());
            }

            if !header.flags.transposed
                && (header.flags.reference_corner == ReferenceCorner::TopLeft
                    || header.flags.reference_corner == ReferenceCorner::BottomLeft)
            {
                current_s = current_s
                    .checked_add(symbol_width - 1)
                    .ok_or(OverflowError::PlacementCoordinate)?;
            } else if header.flags.transposed
                && (header.flags.reference_corner == ReferenceCorner::TopLeft
                    || header.flags.reference_corner == ReferenceCorner::TopRight)
            {
                current_s = current_s
                    .checked_add(symbol_height - 1)
                    .ok_or(OverflowError::PlacementCoordinate)?;
            }

            instance_count += 1;
        }
    }

    Ok(())
}

enum SymbolBitmap {
    Reference(usize),
    Owned(Bitmap),
}

fn decode_symbol_instance_bitmap(
    ctx: &mut DecodeContext<'_, '_>,
    symbols: SymbolBitmaps<'_>,
    header: &TextRegionHeader<'_>,
    symbol_id: usize,
    pixels: &mut PixelAllowance,
    budget: &mut MemoryBudget,
) -> Result<SymbolBitmap> {
    if !header.flags.use_refinement || ctx.read_refinement_flag()? == 0 {
        return Ok(SymbolBitmap::Reference(symbol_id));
    }

    let reference_bitmap = symbols.get(symbol_id).ok_or(SymbolError::OutOfRange)?;

    let rdw = ctx.read_refinement_delta_width()?;
    let rdh = ctx.read_refinement_delta_height()?;
    let rdx = ctx.read_refinement_x_offset()?;
    let rdy = ctx.read_refinement_y_offset()?;

    let refined_width = (reference_bitmap.width as i32)
        .checked_add(rdw)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(OverflowError::BitmapDimension)?;
    let refined_height = (reference_bitmap.height as i32)
        .checked_add(rdh)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or(OverflowError::BitmapDimension)?;
    let reference_x_offset = rdw
        .div_euclid(2)
        .checked_add(rdx)
        .ok_or(OverflowError::ReferenceOffset)?;
    let reference_y_offset = rdh
        .div_euclid(2)
        .checked_add(rdy)
        .ok_or(OverflowError::ReferenceOffset)?;

    pixels.take(refined_width, refined_height)?;
    let mut refined_bitmap = Bitmap::new(refined_width, refined_height, budget)?;

    ctx.decode_refinement_bitmap(
        &mut refined_bitmap,
        reference_bitmap,
        reference_x_offset,
        reference_y_offset,
        header.flags.refinement_template,
        &header.refinement_at_pixels,
    )?;

    Ok(SymbolBitmap::Owned(refined_bitmap))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
