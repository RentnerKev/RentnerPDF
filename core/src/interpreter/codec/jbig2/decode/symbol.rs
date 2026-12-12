//! Symbol dictionaries (T.88 6.5): symbol bitmaps grouped in height classes, coded one by
//! one, as refinements or aggregations of earlier symbols, or as a collective bitmap per
//! height class, and the list of symbols the dictionary exports.

use std::sync::Arc;

use crate::interpreter::codec::jbig2::bitmap::{Bitmap, WORD_BITS, WORD_BYTES, Word};
use crate::interpreter::codec::jbig2::decode::generic::{
    decode_bitmap_mmr, parse_adaptive_template_pixels,
};
use crate::interpreter::codec::jbig2::decode::text::{
    DecodeContext, ReferenceCorner, SymbolBitmaps, TextRegionContexts, TextRegionFlags,
    TextRegionHeader, TextRegionHuffmanFlags, decode_with,
};
use crate::interpreter::codec::jbig2::decode::{
    AdaptiveTemplatePixel, CombinationOperator, RefinementTemplate, RegionSegmentInfo, Template,
    parse_refinement_at_pixels,
};
use crate::interpreter::codec::jbig2::decode::{generic, generic_refinement};
use crate::interpreter::codec::jbig2::error::{
    DecodeError, HuffmanError, OverflowError, ParseError, Result, SymbolError, bail,
};
use crate::interpreter::codec::jbig2::huffman_table::{
    HuffmanTable, TABLE_B1, TABLE_B2, TABLE_B3, TABLE_B4, TABLE_B5, TABLE_B15,
};
use crate::interpreter::codec::jbig2::integer_decoder::IntegerDecoder;
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::jbig2::reader::Reader;
use crate::interpreter::codec::jbig2::work::InstanceAllowance;
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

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
pub(crate) struct RetainedContexts {
    pub(crate) template: Template,
    pub(crate) refinement_template: RefinementTemplate,
    pub(crate) generic_region: Vec<ArithmeticDecoderContext>,
    pub(crate) refinement_region: Vec<ArithmeticDecoderContext>,
}

impl RetainedContexts {
    fn memory_size(&self) -> usize {
        size_of_val(self.generic_region.as_slice()) + size_of_val(self.refinement_region.as_slice())
    }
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

struct SymbolDecodeContext<'a> {
    header: &'a SymbolDictionaryHeader<'a>,
    a_ctx: ArithmeticContext<'a>,
    h_ctx: HuffmanContext<'a>,
    symbols: Symbols<'a>,
    // The aggregated symbols of the dictionary share the instances its data pays for.
    instances: InstanceAllowance,
    budget: &'a mut MemoryBudget,
    symbol_widths: Vec<u32>,
    height_class_first_symbol: u32,
    symbols_decoded_count: u32,
    total_width: u32,
    height_class_height: u32,
}

impl SymbolDecodeContext<'_> {
    fn total_symbols(&self) -> u32 {
        self.symbols.input_count() + self.header.num_new_symbols
    }
}

struct ArithmeticContext<'a> {
    decoder: ArithmeticDecoder<'a>,
    height_class_delta_decoder: IntegerDecoder,
    symbol_width_delta_decoder: IntegerDecoder,
    export_run_length_decoder: IntegerDecoder,
    aggregation_instance_count_decoder: IntegerDecoder,
    generic_region_contexts: Vec<ArithmeticDecoderContext>,
    refinement_region_contexts: Vec<ArithmeticDecoderContext>,
    text_region_contexts: Option<TextRegionContexts>,
}

impl<'a> ArithmeticContext<'a> {
    fn new(
        data: &'a [u8],
        header: &SymbolDictionaryHeader<'_>,
        input_contexts: Option<&RetainedContexts>,
        budget: &mut MemoryBudget,
    ) -> Result<Self> {
        let decoder = ArithmeticDecoder::new(data);

        let height_class_delta_decoder = IntegerDecoder::new();
        let symbol_width_delta_decoder = IntegerDecoder::new();
        let export_run_length_decoder = IntegerDecoder::new();
        let aggregation_instance_count_decoder = IntegerDecoder::new();

        let flags = &header.flags;
        let (generic_region_contexts, refinement_region_contexts) = if flags.bitmap_context_used {
            let ctx = input_contexts.ok_or(SymbolError::Invalid)?;

            if ctx.template != flags.template
                || ctx.refinement_template != flags.refinement_template
            {
                bail!(SymbolError::Invalid);
            }

            budget.charge(ctx.memory_size())?;
            (ctx.generic_region.clone(), ctx.refinement_region.clone())
        } else {
            // Huffman coding codes symbol bitmaps with MMR or uncompressed, and only
            // refinements use the refinement contexts; retained contexts have both.
            let retained = flags.bitmap_context_retained;
            let num_contexts = if !flags.use_huffman || retained {
                1 << flags.template.context_bits()
            } else {
                0
            };
            let num_refinement_contexts = if flags.use_refagg || retained {
                1 << flags.refinement_template.context_bits()
            } else {
                0
            };

            budget
                .charge_array::<ArithmeticDecoderContext>(num_contexts + num_refinement_contexts)?;
            (
                vec![ArithmeticDecoderContext::default(); num_contexts],
                vec![ArithmeticDecoderContext::default(); num_refinement_contexts],
            )
        };

        Ok(Self {
            decoder,
            height_class_delta_decoder,
            symbol_width_delta_decoder,
            export_run_length_decoder,
            aggregation_instance_count_decoder,
            generic_region_contexts,
            refinement_region_contexts,
            text_region_contexts: None,
        })
    }
}

struct HuffmanContext<'a> {
    height_class_delta_table: &'a HuffmanTable,
    symbol_width_delta_table: &'a HuffmanTable,
    collective_bitmap_size_table: &'a HuffmanTable,
    aggregation_instance_count_table: &'a HuffmanTable,
    export_run_length_table: &'a HuffmanTable,
    aggregation_symbol_codes: Option<HuffmanTable>,
    reader: Reader<'a>,
}

impl<'a> HuffmanContext<'a> {
    fn new(
        data: &'a [u8],
        header: &SymbolDictionaryHeader<'_>,
        referred_tables: &'a [HuffmanTable],
    ) -> Result<Self> {
        let reader = Reader::new(data);

        let custom_count = [
            header.flags.delta_height_table == HuffmanTableSelection::UserSupplied,
            header.flags.delta_width_table == HuffmanTableSelection::UserSupplied,
            header.flags.collective_bitmap_size_table == HuffmanTableSelection::UserSupplied,
            header.flags.aggregate_instance_table == HuffmanTableSelection::UserSupplied,
        ]
        .into_iter()
        .filter(|x| *x)
        .count();

        if referred_tables.len() < custom_count {
            bail!(HuffmanError::MissingTables);
        }

        let mut custom_table_idx = 0;
        let mut get_custom = || -> &HuffmanTable {
            let table = &referred_tables[custom_table_idx];
            custom_table_idx += 1;
            table
        };

        let mut get_table = |selection: HuffmanTableSelection| -> &HuffmanTable {
            match selection {
                HuffmanTableSelection::TableB1 => &TABLE_B1,
                HuffmanTableSelection::TableB2 => &TABLE_B2,
                HuffmanTableSelection::TableB3 => &TABLE_B3,
                HuffmanTableSelection::TableB4 => &TABLE_B4,
                HuffmanTableSelection::TableB5 => &TABLE_B5,
                HuffmanTableSelection::UserSupplied => get_custom(),
            }
        };

        let height_class_delta_table = get_table(header.flags.delta_height_table);
        let symbol_width_delta_table = get_table(header.flags.delta_width_table);
        let collective_bitmap_size_table = get_table(header.flags.collective_bitmap_size_table);
        let aggregation_instance_count_table = get_table(header.flags.aggregate_instance_table);
        let export_run_length_table = get_table(HuffmanTableSelection::TableB1);

        Ok(Self {
            reader,
            height_class_delta_table,
            symbol_width_delta_table,
            collective_bitmap_size_table,
            aggregation_instance_count_table,
            export_run_length_table,
            aggregation_symbol_codes: None,
        })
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HuffmanTableSelection {
    TableB1,
    TableB2,
    TableB3,
    TableB4,
    TableB5,
    UserSupplied,
}

#[derive(Debug, Clone)]
pub(crate) struct SymbolDictionaryFlags {
    pub(crate) use_huffman: bool,
    pub(crate) use_refagg: bool,
    pub(crate) delta_height_table: HuffmanTableSelection,
    pub(crate) delta_width_table: HuffmanTableSelection,
    pub(crate) collective_bitmap_size_table: HuffmanTableSelection,
    pub(crate) aggregate_instance_table: HuffmanTableSelection,
    pub(crate) bitmap_context_used: bool,
    pub(crate) bitmap_context_retained: bool,
    pub(crate) template: Template,
    pub(crate) refinement_template: RefinementTemplate,
}

#[derive(Debug, Clone)]
pub(crate) struct SymbolDictionaryHeader<'a> {
    pub(crate) flags: SymbolDictionaryFlags,
    pub(crate) adaptive_template_pixels: [AdaptiveTemplatePixel; 4],
    pub(crate) refinement_at_pixels: Vec<AdaptiveTemplatePixel>,
    pub(crate) num_exported_symbols: u32,
    pub(crate) num_new_symbols: u32,
    pub(crate) data: &'a [u8],
}

pub(crate) fn parse<'a>(reader: &mut Reader<'a>) -> Result<SymbolDictionaryHeader<'a>> {
    let flags_word = reader.read_u16().ok_or(ParseError::UnexpectedEof)?;

    let use_huffman = flags_word & 0x0001 != 0;
    let use_refagg = flags_word & 0x0002 != 0;

    let delta_height_table = match (flags_word >> 2) & 0x03 {
        0 => HuffmanTableSelection::TableB4,
        1 => HuffmanTableSelection::TableB5,
        3 => HuffmanTableSelection::UserSupplied,
        _ => bail!(HuffmanError::InvalidSelection),
    };

    let delta_width_table = match (flags_word >> 4) & 0x03 {
        0 => HuffmanTableSelection::TableB2,
        1 => HuffmanTableSelection::TableB3,
        3 => HuffmanTableSelection::UserSupplied,
        _ => bail!(HuffmanError::InvalidSelection),
    };

    let collective_bitmap_size_table = if flags_word & 0x0040 != 0 {
        HuffmanTableSelection::UserSupplied
    } else {
        HuffmanTableSelection::TableB1
    };

    let aggregate_instance_table = if flags_word & 0x0080 != 0 {
        HuffmanTableSelection::UserSupplied
    } else {
        HuffmanTableSelection::TableB1
    };

    let bitmap_context_used = flags_word & 0x0100 != 0;
    let bitmap_context_retained = flags_word & 0x0200 != 0;
    let template = Template::from_byte((flags_word >> 10) as u8);
    let refinement_template = RefinementTemplate::from_byte((flags_word >> 12) as u8);

    let flags = SymbolDictionaryFlags {
        use_huffman,
        use_refagg,
        delta_height_table,
        delta_width_table,
        collective_bitmap_size_table,
        aggregate_instance_table,
        bitmap_context_used,
        bitmap_context_retained,
        template,
        refinement_template,
    };

    let at_pixels = if !use_huffman {
        parse_adaptive_template_pixels(reader, template)?
    } else {
        [AdaptiveTemplatePixel::default(); 4]
    };

    let refinement_at_pixels = if use_refagg && refinement_template == RefinementTemplate::Template0
    {
        parse_refinement_at_pixels(reader)?
    } else {
        Vec::new()
    };
    let num_exported_symbols = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;
    let num_new_symbols = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;

    if num_exported_symbols > MAX_SYMBOLS || num_new_symbols > MAX_SYMBOLS {
        bail!(OverflowError::SymbolCount)
    }

    let data = reader.tail().ok_or(ParseError::UnexpectedEof)?;

    Ok(SymbolDictionaryHeader {
        flags,
        adaptive_template_pixels: at_pixels,
        refinement_at_pixels,
        num_exported_symbols,
        num_new_symbols,
        data,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::interpreter::codec::jbig2::error::DecodeError;

    const REEXPORTED: usize = 1000;

    // A Huffman-coded dictionary with the standard tables and without refinements.
    fn huffman_header(exported: u32, new: u32, data: &[u8]) -> SymbolDictionaryHeader<'_> {
        SymbolDictionaryHeader {
            flags: SymbolDictionaryFlags {
                use_huffman: true,
                use_refagg: false,
                delta_height_table: HuffmanTableSelection::TableB4,
                delta_width_table: HuffmanTableSelection::TableB2,
                collective_bitmap_size_table: HuffmanTableSelection::TableB1,
                aggregate_instance_table: HuffmanTableSelection::TableB1,
                bitmap_context_used: false,
                bitmap_context_retained: false,
                template: Template::Template0,
                refinement_template: RefinementTemplate::Template0,
            },
            adaptive_template_pixels: [AdaptiveTemplatePixel::default(); 4],
            refinement_at_pixels: Vec::new(),
            num_exported_symbols: exported,
            num_new_symbols: new,
            data,
        }
    }

    // A dictionary without new symbols that exports its 1000 input symbols: the export runs
    // 0 (`00000` in table B.1) and 1000 (`110` and 728 in 16 bits).
    fn reexport(budget: &mut MemoryBudget) -> Result<SymbolDictionary> {
        let symbol = Arc::new(Bitmap::new(1, 1, &mut MemoryBudget::new(usize::MAX))?);
        let input = vec![&symbol; REEXPORTED];
        let header = huffman_header(REEXPORTED as u32, 0, &[0x06, 0x02, 0xD8]);

        decode(&header, &input, &[], None, budget)
    }

    fn rows(bitmap: &Bitmap) -> Vec<String> {
        (0..bitmap.height)
            .map(|y| {
                (0..bitmap.width)
                    .map(|x| char::from(b'0' + bitmap.get_pixel(x, y)))
                    .collect()
            })
            .collect()
    }

    // Two symbols of height 2 (`10` in table B.4) and widths 5 and 7 (`1110010` and `110` in
    // B.2, then `111111`), whose uncompressed collective bitmap (`00000` in B.1) has two
    // rows of 12 pixels with set padding bits; both are exported (runs 0 and 2 in B.1).
    #[test]
    fn uncompressed_collective_bitmaps_are_cut_into_symbols() {
        let data = [0xB9, 0x6F, 0xC0, 0x8C, 0x10, 0x73, 0xEF, 0x00, 0x80];
        let header = huffman_header(2, 2, &data);

        let dictionary = decode(&header, &[], &[], None, &mut MemoryBudget::new(usize::MAX));
        let symbols = dictionary.unwrap().exported_symbols;
        assert_eq!(rows(&symbols[0]), ["10001", "01110"]);
        assert_eq!(rows(&symbols[1]), ["1000001", "0111110"]);
    }

    // Dictionaries that re-export the symbols of the dictionaries they refer to hold a list
    // of them each, which the page budget pays for.
    #[test]
    fn reexported_symbols_are_charged_and_retained() {
        let list = REEXPORTED * size_of::<Arc<Bitmap>>();

        let mut budget = MemoryBudget::new(list - 1);
        let error = reexport(&mut budget).err();
        assert_eq!(error, Some(DecodeError::MemoryLimitExceeded));

        let mut budget = MemoryBudget::new(list);
        let dictionary = reexport(&mut budget).unwrap();
        assert_eq!(dictionary.exported_symbols.len(), REEXPORTED);
        assert_eq!(budget.retained(), list);
    }
}
