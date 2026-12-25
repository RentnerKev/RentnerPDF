//! Bitplane decoding of code-blocks (ISO/IEC 15444-1, Annex D), adapted from
//! `hayro-jpeg2000`'s `j2c::bitplane` module.
//!
//! The coefficients of a code-block are coded bitplane by bitplane in three passes
//! (significance propagation, magnitude refinement and cleanup), with the arithmetic decoder
//! or, in the bypass mode, as raw bits. The result is a magnitude and sign per coefficient
//! plus how many bitplanes of it were decoded.

mod coefficients;
mod context;
mod fast_path;
mod labels;
mod passes;

pub(crate) use coefficients::BITPLANE_BIT_SIZE;
pub(crate) use context::{BitPlaneDecodeBuffers, BitPlaneDecodeContext};
use passes::{cleanup_pass, magnitude_refinement_pass, significance_propagation_pass};

use super::build::{CodeBlock, SubBandType};
use super::codestream::CodeBlockStyle;
use super::decode::{DecompositionStorage, TileDecodeContext};
use crate::interpreter::codec::jpx::error::{DecodingError, LimitError, Result, bail};
use crate::interpreter::codec::jpx::reader::BitReader;
use crate::interpreter::codec::mq::{ArithmeticDecoder, ArithmeticDecoderContext};

/// Decode the layers of the given code block into coefficients.
///
/// The result will be stored in the form of a vector of signs and magnitudes
/// in the bitplane decoder context.
pub(crate) fn decode(
    code_block: &CodeBlock,
    sub_band_type: SubBandType,
    total_bitplanes: u8,
    style: &CodeBlockStyle,
    tile_ctx: &mut TileDecodeContext,
    storage: &DecompositionStorage<'_>,
) -> Result<()> {
    tile_ctx
        .bit_plane_decode_context
        .reset(code_block, sub_band_type, style, total_bitplanes);

    // The first coding pass would set bit 31 of the magnitude, which holds the sign;
    // upstream decodes such code-blocks with corrupted signs.
    if code_block.number_of_coding_passes > 0
        && u32::from(tile_ctx.bit_plane_decode_context.bitplanes) > BITPLANE_BIT_SIZE
    {
        bail!(LimitError::TooManyMagnitudeBitplanes);
    }

    decode_inner(
        code_block,
        storage,
        &mut tile_ctx.bit_plane_decode_context,
        &mut tile_ctx.bit_plane_decode_buffers,
    )
    .ok_or(DecodingError::CodeBlockDecodeFailure)?;

    Ok(())
}

fn decode_inner(
    code_block: &CodeBlock,
    storage: &DecompositionStorage<'_>,
    ctx: &mut BitPlaneDecodeContext,
    bp_buffers: &mut BitPlaneDecodeBuffers,
) -> Option<()> {
    bp_buffers.reset();

    let mut last_segment_idx = 0_u8;
    let mut coding_passes = 0_u8;

    // Build a list so that we can associate coding passes with their segments
    // and data more easily.
    for layer in &storage.layers[code_block.layers.start..code_block.layers.end] {
        if let Some(range) = layer.segments.clone() {
            let layer_segments = &storage.segments[range.clone()];
            for segment in layer_segments {
                if segment.idx != last_segment_idx {
                    // Segments are numbered consecutively; upstream asserts it.
                    if Some(segment.idx) != last_segment_idx.checked_add(1) {
                        return None;
                    }

                    bp_buffers
                        .segment_ranges
                        .push(bp_buffers.combined_layers.len());
                    bp_buffers.segment_coding_passes.push(coding_passes);
                    last_segment_idx += 1;
                }

                bp_buffers.combined_layers.extend(segment.data);
                coding_passes = u8::checked_add(coding_passes, segment.coding_passes)?;
            }
        }
    }

    // The packet headers count the passes of both; upstream asserts it.
    if coding_passes != code_block.number_of_coding_passes {
        return None;
    }

    bp_buffers
        .segment_ranges
        .push(bp_buffers.combined_layers.len());
    bp_buffers.segment_coding_passes.push(coding_passes);

    if ctx.style.is_normal_mode() {
        // Only one termination per code block, so we can just decode the
        // whole range in one single go, processing all coding passes at once.
        let mut decoder = ArithmeticDecoder::new(&bp_buffers.combined_layers);
        let end = code_block
            .number_of_coding_passes
            .min(ctx.max_coding_passes);

        if ctx.uses_fast_path() {
            fast_path::handle_coding_passes(0, end, ctx, &mut decoder)?;
        } else {
            handle_coding_passes(0, end, ctx, &mut decoder)?;
        }
    } else {
        // Otherwise, each segment introduces a termination. For "termination on
        // each pass", each segment only covers one coding pass
        // and a termination is introduced every time. Otherwise, for only
        // arithmetic coding bypass, terminations are introduced based on the
        // exact index of the covered coding passes (see Table D.9).
        for segment in 0..bp_buffers.segment_coding_passes.len() - 1 {
            let start_coding_pass = bp_buffers.segment_coding_passes[segment];
            let end_coding_pass =
                bp_buffers.segment_coding_passes[segment + 1].min(ctx.max_coding_passes);

            let data = &bp_buffers.combined_layers
                [bp_buffers.segment_ranges[segment]..bp_buffers.segment_ranges[segment + 1]];

            let use_arithmetic = if ctx.style.selective_arithmetic_coding_bypass {
                if start_coding_pass <= 9 {
                    true
                } else {
                    // Only for cleanup pass.
                    start_coding_pass.is_multiple_of(3)
                }
            } else {
                true
            };

            if use_arithmetic {
                let mut decoder = ArithmeticDecoder::new(data);
                handle_coding_passes(start_coding_pass, end_coding_pass, ctx, &mut decoder)?;
            } else {
                let mut decoder = BypassDecoder::new(data);
                handle_coding_passes(start_coding_pass, end_coding_pass, ctx, &mut decoder)?;
            }
        }
    }

    Some(())
}

fn handle_coding_passes(
    start: u8,
    end: u8,
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut impl BitDecoder,
) -> Option<()> {
    let reset_context_probabilities = ctx.style.reset_context_probabilities;

    for coding_pass in start..end {
        let current_bitplane = coding_pass.div_ceil(3);
        ctx.current_bit_position = ctx.bitplanes - 1 - current_bitplane;

        // The first bitplane only has a cleanup pass, all other bitplanes
        // are in the order SPP -> MRR -> C.
        match coding_pass % 3 {
            0 => {
                cleanup_pass(ctx, decoder)?;

                if ctx.style.segmentation_symbols {
                    // The symbol should be 1010; like upstream, a wrong one is not an error.
                    for _ in 0..4 {
                        decoder.read_bit(ctx.arithmetic_decoder_context(18))?;
                    }
                }

                ctx.reset_for_next_bitplane();
            }
            1 => {
                significance_propagation_pass(ctx, decoder)?;
            }
            _ => {
                magnitude_refinement_pass(ctx, decoder)?;
            }
        }

        if reset_context_probabilities {
            ctx.reset_contexts();
        }
    }

    Some(())
}

// We use a trait so that we can mock the arithmetic decoder for tests.
trait BitDecoder {
    const IS_BYPASS: bool;

    fn read_bit(&mut self, context: &mut ArithmeticDecoderContext) -> Option<u32>;
}

impl BitDecoder for ArithmeticDecoder<'_> {
    const IS_BYPASS: bool = false;

    #[inline(always)]
    fn read_bit(&mut self, context: &mut ArithmeticDecoderContext) -> Option<u32> {
        Some(Self::read_bit(self, context))
    }
}

struct BypassDecoder<'a>(BitReader<'a>);

impl<'a> BypassDecoder<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self(BitReader::new(data))
    }
}

impl BitDecoder for BypassDecoder<'_> {
    const IS_BYPASS: bool = true;

    fn read_bit(&mut self, _: &mut ArithmeticDecoderContext) -> Option<u32> {
        // Pad with ones, matching the arithmetic decoder's 0xFF padding.
        self.0.read_bits_with_stuffing(1).or(Some(1))
    }
}
