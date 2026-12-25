//! The Huffman tables and arithmetic contexts a symbol dictionary is read
//! with.

use super::Symbols;
use super::header::{HuffmanTableSelection, SymbolDictionaryHeader};
use crate::interpreter::codec::jbig2::decode::text::TextRegionContexts;
use crate::interpreter::codec::jbig2::decode::{RefinementTemplate, Template};
use crate::interpreter::codec::jbig2::error::{HuffmanError, Result, SymbolError, bail};
use crate::interpreter::codec::jbig2::huffman_table::{
    HuffmanTable, TABLE_B1, TABLE_B2, TABLE_B3, TABLE_B4, TABLE_B5,
};
use crate::interpreter::codec::jbig2::integer_decoder::IntegerDecoder;
use crate::interpreter::codec::jbig2::memory::MemoryBudget;
use crate::interpreter::codec::jbig2::reader::Reader;
use crate::interpreter::codec::jbig2::work::InstanceAllowance;
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

#[derive(Debug, Clone)]
pub(crate) struct RetainedContexts {
    pub(crate) template: Template,
    pub(crate) refinement_template: RefinementTemplate,
    pub(crate) generic_region: Vec<ArithmeticDecoderContext>,
    pub(crate) refinement_region: Vec<ArithmeticDecoderContext>,
}

impl RetainedContexts {
    pub(super) fn memory_size(&self) -> usize {
        size_of_val(self.generic_region.as_slice()) + size_of_val(self.refinement_region.as_slice())
    }
}

pub(super) struct SymbolDecodeContext<'a> {
    pub(super) header: &'a SymbolDictionaryHeader<'a>,
    pub(super) a_ctx: ArithmeticContext<'a>,
    pub(super) h_ctx: HuffmanContext<'a>,
    pub(super) symbols: Symbols<'a>,
    // The aggregated symbols of the dictionary share the instances its data pays for.
    pub(super) instances: InstanceAllowance,
    pub(super) budget: &'a mut MemoryBudget,
    pub(super) symbol_widths: Vec<u32>,
    pub(super) height_class_first_symbol: u32,
    pub(super) symbols_decoded_count: u32,
    pub(super) total_width: u32,
    pub(super) height_class_height: u32,
}

impl SymbolDecodeContext<'_> {
    pub(super) fn total_symbols(&self) -> u32 {
        self.symbols.input_count() + self.header.num_new_symbols
    }
}

pub(super) struct ArithmeticContext<'a> {
    pub(super) decoder: ArithmeticDecoder<'a>,
    pub(super) height_class_delta_decoder: IntegerDecoder,
    pub(super) symbol_width_delta_decoder: IntegerDecoder,
    pub(super) export_run_length_decoder: IntegerDecoder,
    pub(super) aggregation_instance_count_decoder: IntegerDecoder,
    pub(super) generic_region_contexts: Vec<ArithmeticDecoderContext>,
    pub(super) refinement_region_contexts: Vec<ArithmeticDecoderContext>,
    pub(super) text_region_contexts: Option<TextRegionContexts>,
}

impl<'a> ArithmeticContext<'a> {
    pub(super) fn new(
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

pub(super) struct HuffmanContext<'a> {
    pub(super) height_class_delta_table: &'a HuffmanTable,
    pub(super) symbol_width_delta_table: &'a HuffmanTable,
    pub(super) collective_bitmap_size_table: &'a HuffmanTable,
    pub(super) aggregation_instance_count_table: &'a HuffmanTable,
    pub(super) export_run_length_table: &'a HuffmanTable,
    pub(super) aggregation_symbol_codes: Option<HuffmanTable>,
    pub(super) reader: Reader<'a>,
}

impl<'a> HuffmanContext<'a> {
    pub(super) fn new(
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
