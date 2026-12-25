//! Symbol dictionaries (T.88 6.5): symbol bitmaps grouped in height classes, coded one by
//! one, as refinements or aggregations of earlier symbols, or as a collective bitmap per
//! height class, and the list of symbols the dictionary exports.

mod contexts;
mod header;

use std::sync::Arc;

pub(crate) use contexts::RetainedContexts;
use contexts::{ArithmeticContext, HuffmanContext, SymbolDecodeContext};
pub(crate) use header::{SymbolDictionaryHeader, parse};

use crate::interpreter::codec::jbig2::bitmap::{Bitmap, WORD_BITS, WORD_BYTES, Word};
use crate::interpreter::codec::jbig2::decode::generic::decode_bitmap_mmr;
use crate::interpreter::codec::jbig2::decode::text::{
    DecodeContext, ReferenceCorner, SymbolBitmaps, TextRegionContexts, TextRegionFlags,
    TextRegionHeader, TextRegionHuffmanFlags, decode_with,
};
use crate::interpreter::codec::jbig2::decode::{
    CombinationOperator, RegionSegmentInfo, generic, generic_refinement,
};
use crate::interpreter::codec::jbig2::error::{
    DecodeError, HuffmanError, OverflowError, ParseError, Result, SymbolError, bail,
};
use crate::interpreter::codec::jbig2::huffman_table::{HuffmanTable, TABLE_B1, TABLE_B15};
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::jbig2::work::InstanceAllowance;
use crate::interpreter::codec::mq::ArithmeticDecoder;

pub(crate) const MAX_SYMBOLS: u32 = 1 << 20;

pub(crate) fn decode(
    header: &SymbolDictionaryHeader<'_>,
    input_symbols: &[&Arc<Bitmap>],
    referred_tables: &[HuffmanTable],
    input_contexts: Option<&RetainedContexts>,
    budget: &mut MemoryBudget,
) -> Result<SymbolDictionary> {
    let num_new_symbols = header.num_new_symbols;
    let capacity = (num_new_symbols as usize).min(header.data.len());
    let a_ctx = ArithmeticContext::new(header.data, header, input_contexts, budget)?;

    let mut ctx = SymbolDecodeContext {
        a_ctx,
        h_ctx: HuffmanContext::new(header.data, header, referred_tables)?,
        symbols: Symbols::new(input_symbols, capacity),
        instances: InstanceAllowance::for_data(header.data),
        symbol_widths: Vec::with_capacity(capacity),
        height_class_first_symbol: 0,
        symbols_decoded_count: 0,
        total_width: 0,
        height_class_height: 0,
        header,
        budget,
    };

    let read_height_class_delta = |ctx: &mut SymbolDecodeContext<'_>| {
        if ctx.header.flags.use_huffman {
            ctx.h_ctx
                .height_class_delta_table
                .decode(&mut ctx.h_ctx.reader)
        } else {
            Ok(ctx
                .a_ctx
                .height_class_delta_decoder
                .decode(&mut ctx.a_ctx.decoder))
        }
    };

    let read_symbol_width_delta = |ctx: &mut SymbolDecodeContext<'_>| {
        if ctx.header.flags.use_huffman {
            ctx.h_ctx
                .symbol_width_delta_table
                .decode(&mut ctx.h_ctx.reader)
        } else {
            Ok(ctx
                .a_ctx
                .symbol_width_delta_decoder
                .decode(&mut ctx.a_ctx.decoder))
        }
    };

    let mut remaining_empty_height_classes = num_new_symbols;

    while ctx.symbols_decoded_count < num_new_symbols {
        let height_class_delta =
            read_height_class_delta(&mut ctx)?.ok_or(SymbolError::UnexpectedOob)?;

        ctx.height_class_height = ctx
            .height_class_height
            .checked_add_signed(height_class_delta)
            .ok_or(OverflowError::BitmapDimension)?;

        let mut symbol_width: u32 = 0;
        ctx.total_width = 0;
        ctx.height_class_first_symbol = ctx.symbols_decoded_count;

        while let Some(width_delta) = read_symbol_width_delta(&mut ctx)? {
            // Prevent infinite loop for invalid files.
            if ctx.symbols_decoded_count >= num_new_symbols {
                bail!(SymbolError::TooManySymbols);
            }

            symbol_width = symbol_width
                .checked_add_signed(width_delta)
                .ok_or(OverflowError::BitmapDimension)?;
            ctx.total_width = ctx
                .total_width
                .checked_add(symbol_width)
                .ok_or(OverflowError::BitmapDimension)?;

            match (ctx.header.flags.use_huffman, ctx.header.flags.use_refagg) {
                (false, false) => {
                    let mut region =
                        Bitmap::new(symbol_width, ctx.height_class_height, ctx.budget)?;
                    generic::decode_bitmap_arithmetic_coding(
                        &mut region,
                        &mut ctx.a_ctx.decoder,
                        &mut ctx.a_ctx.generic_region_contexts,
                        ctx.header.flags.template,
                        false,
                        &ctx.header.adaptive_template_pixels,
                    )?;

                    ctx.symbols.new.push(Arc::new(region));
                }
                (true, false) => {
                    ctx.symbol_widths.push(symbol_width);
                }
                (_, true) => {
                    let symbol = decode_refinement_aggregation_bitmap(&mut ctx, symbol_width)?;

                    ctx.symbols.new.push(Arc::new(symbol));
                }
            }

            ctx.symbols_decoded_count += 1;
        }

        if ctx.symbols_decoded_count == ctx.height_class_first_symbol {
            remaining_empty_height_classes = remaining_empty_height_classes
                .checked_sub(1)
                .ok_or(SymbolError::Invalid)?;
        }

        if ctx.header.flags.use_huffman && !ctx.header.flags.use_refagg {
            decode_height_class_collective_bitmap(&mut ctx)?;
        }
    }

    let exported = export_symbols(&mut ctx)?;
    ctx.budget.retain(size_of_val(exported.as_slice()));

    let retained_contexts = if ctx.header.flags.bitmap_context_retained {
        let contexts = RetainedContexts {
            template: ctx.header.flags.template,
            refinement_template: ctx.header.flags.refinement_template,
            generic_region: ctx.a_ctx.generic_region_contexts,
            refinement_region: ctx.a_ctx.refinement_region_contexts,
        };
        ctx.budget.retain(contexts.memory_size());
        Some(contexts)
    } else {
        None
    };

    Ok(SymbolDictionary {
        exported_symbols: exported,
        retained_contexts,
    })
}

#[derive(Debug, Clone)]
pub(crate) struct SymbolDictionary {
    pub(crate) exported_symbols: Vec<Arc<Bitmap>>,
    pub(crate) retained_contexts: Option<RetainedContexts>,
}

fn decode_refinement_aggregation_bitmap(
    ctx: &mut SymbolDecodeContext<'_>,
    symbol_width: u32,
) -> Result<Bitmap> {
    let aggregation_instance_count = if ctx.header.flags.use_huffman {
        ctx.h_ctx
            .aggregation_instance_count_table
            .decode(&mut ctx.h_ctx.reader)?
    } else {
        ctx.a_ctx
            .aggregation_instance_count_decoder
            .decode(&mut ctx.a_ctx.decoder)
    }
    .ok_or(DecodeError::Symbol(SymbolError::UnexpectedOob))?;

    if aggregation_instance_count == 1 {
        decode_refinement_bitmap(ctx, symbol_width)
    } else if aggregation_instance_count > 1 {
        decode_aggregation_bitmap(ctx, symbol_width, aggregation_instance_count as u32)
    } else {
        Err(DecodeError::Symbol(SymbolError::Invalid))
    }
}

fn decode_refinement_bitmap(
    ctx: &mut SymbolDecodeContext<'_>,
    symbol_width: u32,
) -> Result<Bitmap> {
    let use_huffman = ctx.header.flags.use_huffman;
    let mut symbol_code_length = 32 - (ctx.total_symbols() - 1).leading_zeros();

    let (symbol_id, refinement_x_offset, refinement_y_offset) = if use_huffman {
        symbol_code_length = symbol_code_length.max(1);

        let symbol_id = ctx
            .h_ctx
            .reader
            .read_bits(symbol_code_length as u8)
            .ok_or(ParseError::UnexpectedEof)? as usize;

        let refinement_x_offset = TABLE_B15
            .decode(&mut ctx.h_ctx.reader)?
            .ok_or(HuffmanError::UnexpectedOob)?;

        let refinement_y_offset = TABLE_B15
            .decode(&mut ctx.h_ctx.reader)?
            .ok_or(HuffmanError::UnexpectedOob)?;

        (symbol_id, refinement_x_offset, refinement_y_offset)
    } else {
        // Contexts are shared across all bitmaps of the dictionary.
        let contexts = ctx
            .a_ctx
            .text_region_contexts
            .get_or_insert_with(|| TextRegionContexts::new(symbol_code_length));

        let symbol_id = contexts.iaid.decode(&mut ctx.a_ctx.decoder) as usize;

        let refinement_x_offset = contexts
            .iardx
            .decode(&mut ctx.a_ctx.decoder)
            .ok_or(SymbolError::UnexpectedOob)?;

        let refinement_y_offset = contexts
            .iardy
            .decode(&mut ctx.a_ctx.decoder)
            .ok_or(SymbolError::UnexpectedOob)?;

        (symbol_id, refinement_x_offset, refinement_y_offset)
    };

    let reference_region = ctx.symbols.get(symbol_id).ok_or(SymbolError::OutOfRange)?;
    let mut region = Bitmap::new(symbol_width, ctx.height_class_height, ctx.budget)?;

    if use_huffman {
        let bitmap_size = TABLE_B1
            .decode(&mut ctx.h_ctx.reader)?
            .ok_or(HuffmanError::UnexpectedOob)? as usize;
        ctx.h_ctx.reader.align();

        let bitmap_data = ctx
            .h_ctx
            .reader
            .read_bytes(bitmap_size)
            .ok_or(ParseError::UnexpectedEof)?;

        let mut bitmap_decoder = ArithmeticDecoder::new(bitmap_data);

        generic_refinement::decode_bitmap(
            &mut bitmap_decoder,
            &mut ctx.a_ctx.refinement_region_contexts,
            &mut region,
            reference_region,
            refinement_x_offset,
            refinement_y_offset,
            ctx.header.flags.refinement_template,
            &ctx.header.refinement_at_pixels,
            false,
        )?;
    } else {
        generic_refinement::decode_bitmap(
            &mut ctx.a_ctx.decoder,
            &mut ctx.a_ctx.refinement_region_contexts,
            &mut region,
            reference_region,
            refinement_x_offset,
            refinement_y_offset,
            ctx.header.flags.refinement_template,
            &ctx.header.refinement_at_pixels,
            false,
        )?;
    }

    Ok(region)
}

fn decode_aggregation_bitmap(
    ctx: &mut SymbolDecodeContext<'_>,
    symbol_width: u32,
    aggregation_instance_count: u32,
) -> Result<Bitmap> {
    let use_huffman = ctx.header.flags.use_huffman;

    let symbol_code_length = 32 - (ctx.total_symbols() - 1).leading_zeros();

    let symbol_id_table = if use_huffman {
        if ctx.h_ctx.aggregation_symbol_codes.is_none() {
            ctx.h_ctx.aggregation_symbol_codes = Some(HuffmanTable::build_uniform(
                ctx.total_symbols(),
                symbol_code_length.max(1),
            )?);
        }

        ctx.h_ctx.aggregation_symbol_codes.clone()
    } else {
        None
    };

    let huffman_flags = if use_huffman {
        Some(TextRegionHuffmanFlags {
            first_s_table: 0,
            delta_s_table: 0,
            delta_t_table: 0,
            refinement_width_table: 1,
            refinement_height_table: 1,
            refinement_x_table: 1,
            refinement_y_table: 1,
            refinement_size_table: 0,
        })
    } else {
        None
    };

    let header = TextRegionHeader {
        region_info: RegionSegmentInfo {
            width: symbol_width,
            height: ctx.height_class_height,
            x_location: 0,
            y_location: 0,
            combination_operator: CombinationOperator::Or,
        },
        flags: TextRegionFlags {
            use_huffman,
            use_refinement: true,
            log_strip_size: 0,
            reference_corner: ReferenceCorner::TopLeft,
            transposed: false,
            combination_operator: CombinationOperator::Or,
            default_pixel: false,
            delta_s_offset: 0,
            refinement_template: ctx.header.flags.refinement_template,
        },
        huffman_flags,
        refinement_at_pixels: ctx.header.refinement_at_pixels.clone(),
        num_instances: aggregation_instance_count,
        symbol_id_table,
        data: &[], // Data comes from parent decoder context, not the header.
    };

    let decode_ctx = if use_huffman {
        DecodeContext::new_huffman(
            &mut ctx.h_ctx.reader,
            &header,
            &[],
            &mut ctx.a_ctx.refinement_region_contexts,
        )?
    } else {
        let contexts = ctx
            .a_ctx
            .text_region_contexts
            .get_or_insert_with(|| TextRegionContexts::new(symbol_code_length));

        DecodeContext::new_arithmetic(
            &mut ctx.a_ctx.decoder,
            contexts,
            &mut ctx.a_ctx.refinement_region_contexts,
        )
    };

    let mut bitmap = Bitmap::new_with(
        header.region_info.width,
        header.region_info.height,
        header.region_info.x_location,
        header.region_info.y_location,
        header.flags.default_pixel,
        ctx.budget,
    )?;
    decode_with(
        decode_ctx,
        SymbolBitmaps::new(ctx.symbols.input, &ctx.symbols.new),
        &header,
        &mut bitmap,
        &mut ctx.instances,
        ctx.budget,
    )?;
    Ok(bitmap)
}

struct Symbols<'a> {
    input: &'a [&'a Arc<Bitmap>],
    new: Vec<Arc<Bitmap>>,
}

impl<'a> Symbols<'a> {
    fn new(input: &'a [&'a Arc<Bitmap>], capacity: usize) -> Self {
        Self {
            input,
            new: Vec::with_capacity(capacity),
        }
    }

    fn input_count(&self) -> u32 {
        self.input.len() as u32
    }

    fn get(&self, index: usize) -> Option<&Arc<Bitmap>> {
        if index < self.input.len() {
            Some(self.input[index])
        } else {
            self.new.get(index - self.input.len())
        }
    }
}

fn decode_height_class_collective_bitmap(ctx: &mut SymbolDecodeContext<'_>) -> Result<()> {
    let bitmap_size = ctx
        .h_ctx
        .collective_bitmap_size_table
        .decode(&mut ctx.h_ctx.reader)?
        .ok_or(HuffmanError::UnexpectedOob)?;
    let bitmap_size = u32::try_from(bitmap_size).map_err(|_| OverflowError::BitmapDimension)?;

    ctx.h_ctx.reader.align();

    let collective_bitmap = if bitmap_size == 0 {
        let row_bytes = ctx.total_width.div_ceil(8) as usize;
        let data = row_bytes
            .checked_mul(ctx.height_class_height as usize)
            .and_then(|len| ctx.h_ctx.reader.read_bytes(len))
            .ok_or(ParseError::UnexpectedEof)?;

        let mut bitmap = Bitmap::new(ctx.total_width, ctx.height_class_height, ctx.budget)?;
        let stride = bitmap.stride as usize;
        // Bits past the width stay zero.
        let trailing = ctx.total_width % WORD_BITS;
        let last_mask: Word = if trailing == 0 {
            !0
        } else {
            !0 << (WORD_BITS - trailing)
        };

        if row_bytes > 0 {
            for (row, words) in data
                .chunks_exact(row_bytes)
                .zip(bitmap.data.chunks_exact_mut(stride))
            {
                for (word, bytes) in words.iter_mut().zip(row.chunks(WORD_BYTES as usize)) {
                    let mut be_bytes = [0; WORD_BYTES as usize];
                    be_bytes[..bytes.len()].copy_from_slice(bytes);
                    *word = Word::from_be_bytes(be_bytes);
                }

                if let Some(last) = words.last_mut() {
                    *last &= last_mask;
                }
            }
        }
        bitmap
    } else {
        let bitmap_data = ctx
            .h_ctx
            .reader
            .read_bytes(bitmap_size as usize)
            .ok_or(ParseError::UnexpectedEof)?;

        let mut bitmap = Bitmap::new(ctx.total_width, ctx.height_class_height, ctx.budget)?;
        let _ = decode_bitmap_mmr(&mut bitmap, bitmap_data);
        bitmap
    };

    let mut x_offset: u32 = 0;

    for symbol_idx in ctx.height_class_first_symbol..ctx.symbols_decoded_count {
        let symbol_width = ctx.symbol_widths[symbol_idx as usize];
        let mut symbol = Bitmap::new(symbol_width, ctx.height_class_height, ctx.budget)?;

        for y in 0..ctx.height_class_height {
            let src_bit_offset = x_offset % WORD_BITS;
            let src_word_start = x_offset / WORD_BITS;
            let dest_row = (y * symbol.stride) as usize;

            for w in 0..symbol.stride {
                let sw = src_word_start + w;
                let src1 = collective_bitmap.get_word(y, sw);
                let word = if src_bit_offset == 0 {
                    src1
                } else {
                    let src2 = collective_bitmap.get_word(y, sw + 1);
                    (src1 << src_bit_offset) | (src2 >> (WORD_BITS - src_bit_offset))
                };
                symbol.data[dest_row + w as usize] = word;
            }

            let trailing = symbol_width % WORD_BITS;
            if trailing != 0 && symbol.stride > 0 {
                let last = dest_row + (symbol.stride - 1) as usize;
                symbol.data[last] &= !0 << (WORD_BITS - trailing);
            }
        }

        ctx.symbols.new.push(Arc::new(symbol));
        x_offset = x_offset
            .checked_add(symbol_width)
            .ok_or(OverflowError::Index)?;
    }

    Ok(())
}

fn export_symbols(ctx: &mut SymbolDecodeContext<'_>) -> Result<Vec<Arc<Bitmap>>> {
    let total_symbols = ctx.total_symbols();

    let mut read_run_length = || -> Result<u32> {
        let value = if ctx.header.flags.use_huffman {
            ctx.h_ctx
                .export_run_length_table
                .decode(&mut ctx.h_ctx.reader)?
        } else {
            ctx.a_ctx
                .export_run_length_decoder
                .decode(&mut ctx.a_ctx.decoder)
        }
        .ok_or(HuffmanError::UnexpectedOob)?;

        u32::try_from(value).map_err(|_| HuffmanError::InvalidCode.into())
    };
    let num_exported = ctx.header.num_exported_symbols.min(total_symbols) as usize;
    ctx.budget.charge_array::<Arc<Bitmap>>(num_exported)?;
    let mut exported = Vec::with_capacity(num_exported);
    let mut index: u32 = 0;
    let mut should_export = false;
    let mut remaining_runs = total_symbols.saturating_mul(2).saturating_add(2);

    while index < total_symbols {
        remaining_runs = remaining_runs.checked_sub(1).ok_or(SymbolError::Invalid)?;
        let run_length = read_run_length()?;

        let end_index = index.checked_add(run_length).ok_or(OverflowError::Index)?;
        if end_index > total_symbols {
            bail!(SymbolError::OutOfRange);
        }

        if should_export {
            if exported.len() + (run_length as usize) > num_exported {
                bail!(SymbolError::NoSymbols);
            }

            for symbol_idx in index..end_index {
                let symbol = ctx
                    .symbols
                    .get(symbol_idx as usize)
                    .ok_or(SymbolError::OutOfRange)?;
                if symbol_idx >= ctx.symbols.input_count() {
                    ctx.budget.retain(symbol.memory_size());
                }

                exported.push(Arc::clone(symbol));
            }
        }

        index = end_index;
        should_export = !should_export;
    }

    if exported.len() != ctx.header.num_exported_symbols as usize {
        bail!(SymbolError::NoSymbols);
    }

    Ok(exported)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
