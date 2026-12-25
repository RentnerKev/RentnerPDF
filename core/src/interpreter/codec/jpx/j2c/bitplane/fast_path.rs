//! Decodes the common code blocks with the state of a column packed into
//! one integer.

use super::coefficients::COEFFICIENTS_PADDING;
use super::labels::{
    SIGN_CONTEXT_LOOKUP, ZERO_CTX_HH_LOOKUP, ZERO_CTX_HL_LOOKUP, ZERO_CTX_LL_LH_LOOKUP,
};
use super::{ArithmeticDecoder, BitPlaneDecodeContext, SubBandType};

// Note: Credit where credit is due, this fast path borrows some core ideas
// from the OpenJPEG implementation (e.g. the idea to bitpack state into u32),
// but has been adapted to more naturally work with our implementation.

pub(super) fn handle_coding_passes(
    start: u8,
    end: u8,
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
) -> Option<()> {
    let reset_context_probabilities = ctx.style.reset_context_probabilities;

    for coding_pass in start..end {
        let current_bitplane = coding_pass.div_ceil(3);
        ctx.current_bit_position = ctx.bitplanes - 1 - current_bitplane;

        match coding_pass % 3 {
            0 => {
                cleanup_pass(ctx, decoder);

                if ctx.style.segmentation_symbols {
                    // The symbol should be 1010; like upstream, a wrong one is not an error.
                    for _ in 0..4 {
                        decoder.read_bit(&mut ctx.contexts[18]);
                    }
                }

                reset_for_next_bitplane(ctx);
            }
            1 => significance_propagation_pass(ctx, decoder),
            _ => magnitude_refinement_pass(ctx, decoder),
        }

        if reset_context_probabilities {
            ctx.reset_contexts();
        }
    }

    Some(())
}

fn cleanup_pass(ctx: &mut BitPlaneDecodeContext, decoder: &mut ArithmeticDecoder<'_>) {
    let zero_contexts = zero_context_lookup(ctx.sub_band_type);

    for_each_stripe_column(
        ctx,
        #[inline(always)]
        |ctx, column| {
            let mut flags = column.flags;
            let use_rl = flags == 0;

            macro_rules! cleanup {
                ($coefficient_in_stripe:expr) => {
                    cleanup_coefficient(
                        ctx,
                        decoder,
                        zero_contexts,
                        column,
                        &mut flags,
                        $coefficient_in_stripe,
                        true,
                        false,
                    )
                };
            }

            if use_rl {
                let bit = decoder.read_bit(&mut ctx.contexts[17]);

                if bit == 1 {
                    let mut num_zeroes = decoder.read_bit(&mut ctx.contexts[18]);
                    num_zeroes = (num_zeroes << 1) | decoder.read_bit(&mut ctx.contexts[18]);
                    cleanup_from_run_length(
                        ctx,
                        decoder,
                        zero_contexts,
                        column,
                        &mut flags,
                        num_zeroes,
                    );
                }
            } else {
                cleanup!(0);
                cleanup!(1);
                cleanup!(2);
                cleanup!(3);
            }

            flags & !FLAG_ZERO_CODED_ALL
        },
    );
}

#[inline(always)]
fn cleanup_from_run_length(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
    zero_contexts: &[u8; 512],
    column: StripeColumn,
    flags: &mut u32,
    num_zeroes: u32,
) {
    macro_rules! decode {
        ($coefficient_in_stripe:expr) => {
            cleanup_coefficient(
                ctx,
                decoder,
                zero_contexts,
                column,
                flags,
                $coefficient_in_stripe,
                false,
                false,
            )
        };
    }

    macro_rules! significant {
        ($coefficient_in_stripe:expr) => {
            cleanup_coefficient(
                ctx,
                decoder,
                zero_contexts,
                column,
                flags,
                $coefficient_in_stripe,
                false,
                true,
            )
        };
    }

    match num_zeroes {
        0 => {
            significant!(0);
            decode!(1);
            decode!(2);
            decode!(3);
        }
        1 => {
            significant!(1);
            decode!(2);
            decode!(3);
        }
        2 => {
            significant!(2);
            decode!(3);
        }
        _ => significant!(3),
    }
}

#[inline(always)]
#[allow(
    clippy::too_many_arguments,
    reason = "upstream's hot-path helper, kept as it is"
)]
fn cleanup_coefficient(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
    zero_contexts: &[u8; 512],
    column: StripeColumn,
    flags: &mut u32,
    coefficient_in_stripe: u32,
    check_flags: bool,
    already_known_significant: bool,
) {
    debug_assert!(coefficient_in_stripe < 4);
    let shift = coefficient_in_stripe * FLAGS_PER_COEFFICIENT;

    if !check_flags || (*flags & ((FLAG_SIGNIFICANT_THIS | FLAG_ZERO_CODED_THIS) << shift)) == 0 {
        if !already_known_significant {
            let ctx_label =
                zero_contexts[((*flags >> shift) & FLAG_SIGNIFICANT_NEIGHBORS) as usize];
            if decoder.read_bit(&mut ctx.contexts[ctx_label as usize]) == 0 {
                return;
            }
        }

        let coefficient_idx =
            column.coefficient_idx + coefficient_in_stripe as usize * column.stride;
        push_magnitude_bit(ctx, coefficient_idx, 1);
        let sign = decode_sign_bit(ctx, decoder, column, *flags, coefficient_in_stripe);
        set_sign(ctx, coefficient_idx, sign as u8);
        set_significant(ctx, column, flags, coefficient_in_stripe, sign);
    }
}

fn significance_propagation_pass(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
) {
    let zero_contexts = zero_context_lookup(ctx.sub_band_type);

    for_each_stripe_column(
        ctx,
        #[inline(always)]
        |ctx, column| {
            let mut flags = column.flags;

            macro_rules! propagate {
                ($coefficient_in_stripe:expr) => {
                    significance_propagation_coefficient(
                        ctx,
                        decoder,
                        zero_contexts,
                        column,
                        &mut flags,
                        $coefficient_in_stripe,
                    )
                };
            }

            if flags != 0 {
                propagate!(0);
                propagate!(1);
                propagate!(2);
                propagate!(3);
            }

            flags
        },
    );
}

#[inline(always)]
fn significance_propagation_coefficient(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
    zero_contexts: &[u8; 512],
    column: StripeColumn,
    flags: &mut u32,
    coefficient_in_stripe: u32,
) {
    debug_assert!(coefficient_in_stripe < 4);
    let shift = coefficient_in_stripe * FLAGS_PER_COEFFICIENT;
    let shifted_flags = *flags >> shift;
    let should_propagate = shifted_flags & (FLAG_SIGNIFICANT_THIS | FLAG_ZERO_CODED_THIS) == 0
        && shifted_flags & FLAG_SIGNIFICANT_NEIGHBORS != 0;

    if should_propagate {
        let ctx_label = zero_contexts[(shifted_flags & FLAG_SIGNIFICANT_NEIGHBORS) as usize];
        let bit = decoder.read_bit(&mut ctx.contexts[ctx_label as usize]);
        *flags |= FLAG_ZERO_CODED_THIS << shift;

        if bit == 1 {
            let coefficient_idx =
                column.coefficient_idx + coefficient_in_stripe as usize * column.stride;
            push_magnitude_bit(ctx, coefficient_idx, bit);

            let sign = decode_sign_bit(ctx, decoder, column, *flags, coefficient_in_stripe);
            set_sign(ctx, coefficient_idx, sign as u8);
            set_significant(ctx, column, flags, coefficient_in_stripe, sign);
        }
    }
}

fn magnitude_refinement_pass(ctx: &mut BitPlaneDecodeContext, decoder: &mut ArithmeticDecoder<'_>) {
    for_each_stripe_column(
        ctx,
        #[inline(always)]
        |ctx, column| {
            let mut flags = column.flags;

            macro_rules! refine {
                ($coefficient_in_stripe:expr) => {
                    magnitude_refinement_coefficient(
                        ctx,
                        decoder,
                        column,
                        &mut flags,
                        $coefficient_in_stripe,
                    )
                };
            }

            if flags != 0 {
                refine!(0);
                refine!(1);
                refine!(2);
                refine!(3);
            }

            flags
        },
    );
}

#[inline(always)]
fn magnitude_refinement_coefficient(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
    column: StripeColumn,
    flags: &mut u32,
    coefficient_in_stripe: u32,
) {
    let shift = coefficient_in_stripe * FLAGS_PER_COEFFICIENT;
    let shifted_flags = *flags >> shift;
    let should_decode_refinement =
        shifted_flags & (FLAG_SIGNIFICANT_THIS | FLAG_ZERO_CODED_THIS) == FLAG_SIGNIFICANT_THIS;

    if should_decode_refinement {
        let ctx_label = magnitude_refinement_context(shifted_flags);
        let bit = decoder.read_bit(&mut ctx.contexts[ctx_label as usize]);
        let coefficient_idx =
            column.coefficient_idx + coefficient_in_stripe as usize * column.stride;
        if bit == 1 {
            push_magnitude_bit(ctx, coefficient_idx, bit);
        }
        ctx.coefficient_states[coefficient_idx].set_decoded_bit_position(ctx.current_bit_position);
        *flags |= FLAG_MAGNITUDE_REFINED_THIS << shift;
    }
}

#[inline(always)]
fn decode_sign_bit(
    ctx: &mut BitPlaneDecodeContext,
    decoder: &mut ArithmeticDecoder<'_>,
    column: StripeColumn,
    flags: u32,
    coefficient_in_stripe: u32,
) -> u32 {
    let shift = coefficient_in_stripe * FLAGS_PER_COEFFICIENT;
    let shifted_flags = flags >> shift;
    let left_flags = ctx.stripe_flags[column.flag_idx - 1];
    let right_flags = ctx.stripe_flags[column.flag_idx + 1];

    let top_sign = if coefficient_in_stripe == 0 {
        (flags >> FLAG_SIGN_TOP_STRIPE_SHIFT) & 1
    } else {
        (flags >> (FLAG_SIGN_THIS_SHIFT + (coefficient_in_stripe - 1) * 3)) & 1
    };
    let bottom_sign = (flags
        >> (FLAG_SIGN_BOTTOM_THIS_SHIFT + coefficient_in_stripe * FLAGS_PER_COEFFICIENT))
        & 1;
    let left_sign = (left_flags >> (FLAG_SIGN_THIS_SHIFT + shift)) & 1;
    let right_sign = (right_flags >> (FLAG_SIGN_THIS_SHIFT + shift)) & 1;

    let lookup = left_sign
        | (((shifted_flags & FLAG_SIGNIFICANT_TOP) != 0) as u32) << 1
        | (right_sign << 2)
        | (((shifted_flags & FLAG_SIGNIFICANT_LEFT) != 0) as u32) << 3
        | (top_sign << 4)
        | (((shifted_flags & FLAG_SIGNIFICANT_RIGHT) != 0) as u32) << 5
        | (bottom_sign << 6)
        | (((shifted_flags & FLAG_SIGNIFICANT_BOTTOM) != 0) as u32) << 7;

    let (ctx_label, xor_bit) = SIGN_CONTEXT_STRIPE_LOOKUP[lookup as usize];
    decoder.read_bit(&mut ctx.contexts[ctx_label as usize]) ^ xor_bit as u32
}

#[inline(always)]
fn zero_context_lookup(sub_band_type: SubBandType) -> &'static [u8; 512] {
    match sub_band_type {
        SubBandType::LowLow | SubBandType::LowHigh => &ZERO_CTX_LL_LH_STRIPE_LOOKUP,
        SubBandType::HighLow => &ZERO_CTX_HL_STRIPE_LOOKUP,
        SubBandType::HighHigh => &ZERO_CTX_HH_STRIPE_LOOKUP,
    }
}

#[inline(always)]
fn magnitude_refinement_context(flags: u32) -> u8 {
    if flags & FLAG_MAGNITUDE_REFINED_THIS != 0 {
        16
    } else {
        14 + ((flags & FLAG_SIGNIFICANT_NEIGHBORS != 0) as u8)
    }
}

#[inline(always)]
fn reset_for_next_bitplane(ctx: &mut BitPlaneDecodeContext) {
    for flags in &mut ctx.stripe_flags {
        *flags &= !FLAG_ZERO_CODED_ALL;
    }
}

#[derive(Copy, Clone)]
struct StripeColumn {
    flag_idx: usize,
    coefficient_idx: usize,
    flags: u32,
    stride: usize,
}

#[inline(always)]
fn for_each_stripe_column(
    ctx: &mut BitPlaneDecodeContext,
    mut action: impl FnMut(&mut BitPlaneDecodeContext, StripeColumn) -> u32,
) {
    let width = ctx.width as usize;
    let stride = ctx.padded_width as usize;
    let stripe_count = (ctx.height / 4) as usize;
    let padding = COEFFICIENTS_PADDING as usize;
    let mut flag_base = padding * stride + padding;
    let mut coefficient_base = padding * stride + padding;

    for _ in 0..stripe_count {
        for x in 0..width {
            let flag_idx = flag_base + x;
            let column = StripeColumn {
                flag_idx,
                coefficient_idx: coefficient_base + x,
                flags: ctx.stripe_flags[flag_idx],
                stride,
            };
            let flags = action(ctx, column);

            ctx.stripe_flags[flag_idx] = flags;
        }

        flag_base += stride;
        coefficient_base += 4 * stride;
    }
}

#[inline(always)]
fn push_magnitude_bit(ctx: &mut BitPlaneDecodeContext, idx: usize, bit: u32) {
    ctx.coefficients[idx].push_bit_at(bit, ctx.current_bit_position);
}

#[inline(always)]
fn set_sign(ctx: &mut BitPlaneDecodeContext, idx: usize, sign: u8) {
    ctx.coefficients[idx].set_sign(sign);
}

#[inline(always)]
fn set_significant(
    ctx: &mut BitPlaneDecodeContext,
    column: StripeColumn,
    flags: &mut u32,
    coefficient_in_stripe: u32,
    sign: u32,
) {
    let shift = coefficient_in_stripe * FLAGS_PER_COEFFICIENT;
    let coefficient_idx = column.coefficient_idx + coefficient_in_stripe as usize * column.stride;
    ctx.coefficient_states[coefficient_idx].set_decoded_bit_position(ctx.current_bit_position);

    ctx.stripe_flags[column.flag_idx - 1] |= FLAG_SIGNIFICANT_RIGHT << shift;
    *flags |= ((sign << FLAG_SIGN_THIS_SHIFT) | FLAG_SIGNIFICANT_THIS) << shift;
    ctx.stripe_flags[column.flag_idx + 1] |= FLAG_SIGNIFICANT_LEFT << shift;

    if coefficient_in_stripe == 0 {
        let top = column.flag_idx - column.stride;
        ctx.stripe_flags[top] |= (sign << FLAG_SIGN_BOTTOM_STRIPE_SHIFT)
            | (FLAG_SIGNIFICANT_BOTTOM << LAST_COEFFICIENT_SHIFT);
        ctx.stripe_flags[top - 1] |= FLAG_SIGNIFICANT_BOTTOM_RIGHT << LAST_COEFFICIENT_SHIFT;
        ctx.stripe_flags[top + 1] |= FLAG_SIGNIFICANT_BOTTOM_LEFT << LAST_COEFFICIENT_SHIFT;
    }

    if coefficient_in_stripe == 3 {
        let bottom = column.flag_idx + column.stride;
        ctx.stripe_flags[bottom] |= (sign << FLAG_SIGN_TOP_STRIPE_SHIFT) | FLAG_SIGNIFICANT_TOP;
        ctx.stripe_flags[bottom - 1] |= FLAG_SIGNIFICANT_TOP_RIGHT;
        ctx.stripe_flags[bottom + 1] |= FLAG_SIGNIFICANT_TOP_LEFT;
    }
}

// Lane n's flags are the ones below shifted by 3n; bits 18/31: signs above/below the stripe.
const FLAGS_PER_COEFFICIENT: u32 = 3;
const LAST_COEFFICIENT_SHIFT: u32 = 3 * FLAGS_PER_COEFFICIENT;

const FLAG_SIGNIFICANT_TOP_LEFT: u32 = 1 << 0;
const FLAG_SIGNIFICANT_TOP: u32 = 1 << 1;
const FLAG_SIGNIFICANT_TOP_RIGHT: u32 = 1 << 2;
const FLAG_SIGNIFICANT_LEFT: u32 = 1 << 3;
const FLAG_SIGNIFICANT_THIS: u32 = 1 << 4;
const FLAG_SIGNIFICANT_RIGHT: u32 = 1 << 5;
const FLAG_SIGNIFICANT_BOTTOM_LEFT: u32 = 1 << 6;
const FLAG_SIGNIFICANT_BOTTOM: u32 = 1 << 7;
const FLAG_SIGNIFICANT_BOTTOM_RIGHT: u32 = 1 << 8;
const FLAG_SIGNIFICANT_NEIGHBORS: u32 = FLAG_SIGNIFICANT_TOP_LEFT
    | FLAG_SIGNIFICANT_TOP
    | FLAG_SIGNIFICANT_TOP_RIGHT
    | FLAG_SIGNIFICANT_LEFT
    | FLAG_SIGNIFICANT_RIGHT
    | FLAG_SIGNIFICANT_BOTTOM_LEFT
    | FLAG_SIGNIFICANT_BOTTOM
    | FLAG_SIGNIFICANT_BOTTOM_RIGHT;

const FLAG_SIGN_TOP_STRIPE_SHIFT: u32 = 18;
const FLAG_SIGN_THIS_SHIFT: u32 = 19;
const FLAG_MAGNITUDE_REFINED_THIS: u32 = 1 << 20;
const FLAG_ZERO_CODED_THIS: u32 = 1 << 21;
const FLAG_SIGN_BOTTOM_THIS_SHIFT: u32 = 22;
const FLAG_SIGN_BOTTOM_STRIPE_SHIFT: u32 = 31;
const FLAG_ZERO_CODED_ALL: u32 = (1 << 21) | (1 << 24) | (1 << 27) | (1 << 30);

const SIGN_CONTEXT_STRIPE_LOOKUP: [(u8, u8); 256] = build_sign_context_lookup();

const fn build_sign_context_lookup() -> [(u8, u8); 256] {
    let mut out = [(0, 0); 256];
    let mut lookup = 0;

    while lookup < 256 {
        let left_sign = lookup & 1;
        let top_significance = (lookup >> 1) & 1;
        let right_sign = (lookup >> 2) & 1;
        let left_significance = (lookup >> 3) & 1;
        let top_sign = (lookup >> 4) & 1;
        let right_significance = (lookup >> 5) & 1;
        let bottom_sign = (lookup >> 6) & 1;
        let bottom_significance = (lookup >> 7) & 1;

        let significances = (top_significance << 6)
            | (left_significance << 4)
            | (right_significance << 2)
            | bottom_significance;
        let signs = (top_sign << 6) | (left_sign << 4) | (right_sign << 2) | bottom_sign;
        let merged_significances = ((significances & signs) << 1) | (significances & !signs);

        out[lookup] = SIGN_CONTEXT_LOOKUP[merged_significances];
        lookup += 1;
    }

    out
}

const ZERO_CTX_LL_LH_STRIPE_LOOKUP: [u8; 512] = build_zero_context_lookup(ZERO_CTX_LL_LH_LOOKUP);
const ZERO_CTX_HL_STRIPE_LOOKUP: [u8; 512] = build_zero_context_lookup(ZERO_CTX_HL_LOOKUP);
const ZERO_CTX_HH_STRIPE_LOOKUP: [u8; 512] = build_zero_context_lookup(ZERO_CTX_HH_LOOKUP);

const fn build_zero_context_lookup(source: [u8; 256]) -> [u8; 512] {
    let mut out = [0; 512];
    let mut flags = 0;

    while flags < 512 {
        out[flags] = source[neighbor_byte(flags)];
        flags += 1;
    }

    out
}

const fn neighbor_byte(flags: usize) -> usize {
    ((((flags & FLAG_SIGNIFICANT_TOP_LEFT as usize) != 0) as usize) << 7)
        | ((((flags & FLAG_SIGNIFICANT_TOP as usize) != 0) as usize) << 6)
        | ((((flags & FLAG_SIGNIFICANT_TOP_RIGHT as usize) != 0) as usize) << 5)
        | ((((flags & FLAG_SIGNIFICANT_LEFT as usize) != 0) as usize) << 4)
        | ((((flags & FLAG_SIGNIFICANT_BOTTOM_LEFT as usize) != 0) as usize) << 3)
        | ((((flags & FLAG_SIGNIFICANT_RIGHT as usize) != 0) as usize) << 2)
        | ((((flags & FLAG_SIGNIFICANT_BOTTOM_RIGHT as usize) != 0) as usize) << 1)
        | (((flags & FLAG_SIGNIFICANT_BOTTOM as usize) != 0) as usize)
}
