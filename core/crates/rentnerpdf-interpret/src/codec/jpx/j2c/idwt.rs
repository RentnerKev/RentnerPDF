//! The inverse discrete wavelet transform (ISO/IEC 15444-1, Annex F), adapted from
//! `hayro-jpeg2000`'s `j2c::idwt` module.
//!
//! Each decomposition level interleaves the four sub-bands and filters the result
//! horizontally and then vertically with the lifting steps of the reversible 5-3 or the
//! irreversible 9-7 filter. The lifting runs on eight-sample chunks plus a scalar remainder,
//! exactly as upstream's scalar path does: the chunked and the remainder formulas of the 5-3
//! filter round differently for very large values, so the split has to stay the same.

use super::build::{Decomposition, SubBand};
use super::codestream::WaveletTransform;
use super::decode::{DecompositionStorage, TileDecodeContext};
use super::rect::IntRect;
use crate::codec::jpx::j2c::Header;
use crate::codec::jpx::math::{self, F32x8, LANES};

/// The output from performing the IDWT operation.
pub(crate) struct IDWTOutput {
    /// The buffer that will hold the final coefficients.
    pub(crate) coefficients: Vec<f32>,
    /// The rect that the coefficients belong to. This will be equivalent
    /// to the rectangle that forms the smallest decomposition level. It does
    /// not have to be equivalent to the original size of the tile, as the
    /// sub-bands that form a tile aren't necessarily aligned to it. Therefore,
    /// the samples need to be trimmed to the tile rectangle afterward.
    pub(crate) rect: IntRect,
}

impl Default for IDWTOutput {
    fn default() -> Self {
        Self {
            coefficients: vec![],
            rect: IntRect::from_ltrb(0, 0, u32::MAX, u32::MAX),
        }
    }
}

struct IDWTTempOutput {
    rect: IntRect,
}

/// Apply the inverse discrete wavelet transform (see Annex F). The output
/// will be transformed samples covering the rectangle of the smallest
/// decomposition level.
pub(crate) fn apply(
    storage: &DecompositionStorage<'_>,
    tile_ctx: &mut TileDecodeContext,
    component_idx: usize,
    header: &Header,
    transform: WaveletTransform,
) {
    let tile_decompositions = &storage.tile_decompositions[component_idx];

    let mut decompositions = &storage.decompositions[tile_decompositions.decompositions.clone()];
    // If we requested a lower resolution level, we can skip some decompositions.
    decompositions = &decompositions[..decompositions
        .len()
        .saturating_sub(header.skipped_resolution_levels as usize)];
    let ll_sub_band = &storage.sub_bands[tile_decompositions.first_ll_sub_band];

    // To explain a bit why we have this scratch buffer and another coefficient
    // buffer: During IDWT, we need to continuously interleave the 4 sub-bands
    // into a new buffer, which is then either returned or used as the input
    // for the next decomposition, etc. It would be very inefficient if we
    // kept allocating new buffers each time. Therefore, we try to reuse them,
    // not only for all decompositions of a single tile, but all decompositions
    // of _all_ tiles.
    // Due to the fact that the output from the previous iteration might be
    // used as the input of the next, we need two separate buffers, which
    // are continuously swapped.
    let (scratch_buf, output, rows) = (
        &mut tile_ctx.idwt_scratch_buffer,
        &mut tile_ctx.idwt_output,
        &mut tile_ctx.idwt_rows,
    );

    // The rectangle of a decomposition is exactly the size of its output; upstream reserves
    // one more row and column.
    let buffer_size = |decomposition: &Decomposition| {
        decomposition.rect.width() as usize * decomposition.rect.height() as usize
    };

    let (Some(first), Some(last)) = (decompositions.first(), decompositions.last()) else {
        // Single decomposition, just copy the coefficients from the sub-band.
        output.coefficients.clear();
        output
            .coefficients
            .extend_from_slice(&storage.coefficients[ll_sub_band.coefficients.clone()]);

        output.rect = ll_sub_band.rect;

        return;
    };

    // The coefficient array will always be the one that holds the coefficients
    // from the highest decomposition. Therefore, reserve as much.
    let size = buffer_size(last);
    output
        .coefficients
        .reserve_exact(size.saturating_sub(output.coefficients.len()));

    if let [.., second_to_last, _] = decompositions {
        // The scratch buffer never holds more than the second-to-last decomposition.
        let size = buffer_size(second_to_last);
        scratch_buf.reserve_exact(size.saturating_sub(scratch_buf.len()));
    }

    // Start with the buffer that makes the last decomposition land in `coefficients`.
    let mut use_scratch = decompositions.len().is_multiple_of(2);

    let mut temp_output = filter_2d(
        IDWTInput::from_sub_band(ll_sub_band, storage),
        if use_scratch {
            scratch_buf
        } else {
            &mut output.coefficients
        },
        first,
        transform,
        storage,
        rows,
    );

    for decomposition in decompositions.iter().skip(1) {
        use_scratch = !use_scratch;

        temp_output = if use_scratch {
            filter_2d(
                IDWTInput::from_output(&output.coefficients),
                scratch_buf,
                decomposition,
                transform,
                storage,
                rows,
            )
        } else {
            filter_2d(
                IDWTInput::from_output(scratch_buf),
                &mut output.coefficients,
                decomposition,
                transform,
                storage,
                rows,
            )
        };
    }

    output.rect = temp_output.rect;
}

/// The low-pass and high-pass samples of a row, with one sample of padding on each side,
/// reused for every row of every tile instead of being allocated per decomposition.
#[derive(Default)]
pub(crate) struct RowBuffers {
    low: Vec<f32>,
    high: Vec<f32>,
}

struct IDWTInput<'a> {
    coefficients: &'a [f32],
}

impl<'a> IDWTInput<'a> {
    fn from_sub_band(sub_band: &'a SubBand, storage: &'a DecompositionStorage<'_>) -> Self {
        IDWTInput {
            coefficients: &storage.coefficients[sub_band.coefficients.clone()],
        }
    }

    fn from_output(coefficients: &'a [f32]) -> Self {
        IDWTInput { coefficients }
    }
}

/// The `2D_SR` procedure illustrated in Figure F.6.
fn filter_2d(
    // The LL sub band of the given decomposition level.
    input: IDWTInput<'_>,
    coefficients: &mut Vec<f32>,
    decomposition: &Decomposition,
    transform: WaveletTransform,
    storage: &DecompositionStorage<'_>,
    rows: &mut RowBuffers,
) -> IDWTTempOutput {
    filter_2d_inner(input, coefficients, decomposition, transform, storage, rows);

    IDWTTempOutput {
        rect: decomposition.rect,
    }
}

#[inline(always)]
fn filter_2d_inner(
    input: IDWTInput<'_>,
    coefficients: &mut Vec<f32>,
    decomposition: &Decomposition,
    transform: WaveletTransform,
    storage: &DecompositionStorage<'_>,
    rows: &mut RowBuffers,
) {
    let width = decomposition.rect.width() as usize;
    let height = decomposition.rect.height() as usize;

    // No clearing needed: interleaving overwrites every sample. The buffer
    // was reserved upfront, so this does not reallocate.
    coefficients.resize(width * height, 0.0);

    if width == 0 || height == 0 {
        return;
    }

    interleave_and_filter_horizontal(
        input,
        coefficients,
        decomposition,
        transform,
        storage,
        rows,
    );
    filter_vertical(coefficients, decomposition.rect, transform);
}

/// The `2D_INTERLEAVE` procedure described in F.3.3, combined with the `HOR_SR` procedure from
/// F.3.4.
#[inline(always)]
fn interleave_and_filter_horizontal(
    input: IDWTInput<'_>,
    coefficients: &mut [f32],
    decomposition: &Decomposition,
    transform: WaveletTransform,
    storage: &DecompositionStorage<'_>,
    rows: &mut RowBuffers,
) {
    let IntRect {
        x0: u0,
        x1: u1,
        y0: v0,
        ..
    } = decomposition.rect;
    let width = decomposition.rect.width() as usize;

    let ll = input.coefficients;
    let [hl, lh, hh] = decomposition
        .sub_bands
        .map(|idx| &storage.coefficients[storage.sub_bands[idx].coefficients.clone()]);

    // See Figure F.8.
    let num_low = (u1.div_ceil(2) - u0.div_ceil(2)) as usize;
    let num_high = (u1 / 2 - u0 / 2) as usize;
    let mut filter = HorizontalFilter::new(
        transform,
        u0.is_multiple_of(2),
        num_low,
        num_high,
        rows,
    );

    let (first_low_row, first_high_row) = if v0.is_multiple_of(2) { (0, 1) } else { (1, 0) };
    filter.filter_rows(
        ll,
        hl,
        coefficients
            .chunks_exact_mut(width)
            .skip(first_low_row)
            .step_by(2),
    );
    filter.filter_rows(
        lh,
        hh,
        coefficients
            .chunks_exact_mut(width)
            .skip(first_high_row)
            .step_by(2),
    );
}

/// Filters rows with the `1D_SR` procedure from F.3.6 while their low-pass and high-pass samples
/// are still separate, and interleaves them afterward.
struct HorizontalFilter<'a> {
    transform: WaveletTransform,
    low_first: bool,
    num_low: usize,
    num_high: usize,
    low: &'a mut [f32],
    high: &'a mut [f32],
}

impl<'a> HorizontalFilter<'a> {
    fn new(
        transform: WaveletTransform,
        low_first: bool,
        num_low: usize,
        num_high: usize,
        rows: &'a mut RowBuffers,
    ) -> Self {
        // Stale samples are harmless: each row overwrites the samples, and every lifting step
        // writes the padding before it reads it.
        rows.low.resize(rows.low.len().max(num_low + 2), 0.0);
        rows.high.resize(rows.high.len().max(num_high + 2), 0.0);

        Self {
            transform,
            low_first,
            num_low,
            num_high,
            low: &mut rows.low[..num_low + 2],
            high: &mut rows.high[..num_high + 2],
        }
    }

    #[inline(always)]
    fn filter_rows<'r>(
        &mut self,
        low_band: &[f32],
        high_band: &[f32],
        rows: impl Iterator<Item = &'r mut [f32]>,
    ) {
        for (v, row) in rows.enumerate() {
            self.low[1..=self.num_low]
                .copy_from_slice(&low_band[v * self.num_low..][..self.num_low]);
            self.high[1..=self.num_high]
                .copy_from_slice(&high_band[v * self.num_high..][..self.num_high]);

            filter_1d(self.transform, self);

            let low = &self.low[1..=self.num_low];
            let high = &self.high[1..=self.num_high];

            if self.low_first {
                interleave_row(low, high, row);
            } else {
                interleave_row(high, low, row);
            }
        }
    }
}

impl Lifting for HorizontalFilter<'_> {
    #[inline(always)]
    fn num_samples(&self) -> usize {
        self.num_low + self.num_high
    }

    #[inline(always)]
    fn scale_low(&mut self, factor: f32) {
        scale(&mut self.low[1..=self.num_low], factor);
    }

    #[inline(always)]
    fn scale_high(&mut self, factor: f32) {
        scale(&mut self.high[1..=self.num_high], factor);
    }

    #[inline(always)]
    fn lift_low(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    ) {
        let offset = usize::from(self.low_first);
        lift_band(self.low, self.high, offset, f_chunk, f_scalar);
    }

    #[inline(always)]
    fn lift_high(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    ) {
        let offset = usize::from(!self.low_first);
        lift_band(self.high, self.low, offset, f_chunk, f_scalar);
    }
}

// Both bands have one sample of padding on each side.
#[inline(always)]
fn lift_band(
    target: &mut [f32],
    source: &mut [f32],
    offset: usize,
    f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
    f_scalar: impl Fn(f32, f32, f32) -> f32,
) {
    // The periodic symmetric extension (F.3.7) of a row repeats the edge samples of each band.
    let last = source.len() - 1;
    source[0] = source[1];
    source[last] = source[last - 1];

    let len = target.len() - 2;
    let target = &mut target[1..][..len];
    let left = &source[1 - offset..][..len];
    let right = &source[2 - offset..][..len];

    lift_samples(target, left, right, f_chunk, f_scalar);
}

#[inline(always)]
fn interleave_row(first: &[f32], second: &[f32], output: &mut [f32]) {
    let num_pairs = first.len().min(second.len());
    let (first_chunks, first_rest) = first[..num_pairs].as_chunks::<LANES>();
    let (second_chunks, second_rest) = second[..num_pairs].as_chunks::<LANES>();
    let (output_chunks, output_rest) = output[..num_pairs * 2].as_chunks_mut::<{ 2 * LANES }>();

    for ((f, s), out) in first_chunks.iter().zip(second_chunks).zip(output_chunks) {
        let f = F32x8::from_slice(f);
        let s = F32x8::from_slice(s);
        let (low, high) = out.split_at_mut(LANES);
        f.zip_low(s).store(low);
        f.zip_high(s).store(high);
    }

    let (output_pairs, _) = output_rest.as_chunks_mut::<2>();
    for ((f, s), out) in first_rest.iter().zip(second_rest).zip(output_pairs) {
        *out = [*f, *s];
    }

    if first.len() > num_pairs {
        output[num_pairs * 2] = first[num_pairs];
    }
}

/// The `VER_SR` procedure from F.3.5.
#[inline(always)]
fn filter_vertical(coefficients: &mut [f32], rect: IntRect, transform: WaveletTransform) {
    let mut filter = VerticalFilter {
        coefficients,
        width: rect.width() as usize,
        height: rect.height() as usize,
        low_first: rect.y0.is_multiple_of(2),
    };

    filter_1d(transform, &mut filter);
}

/// Filters all columns at once with the `1D_SR` procedure from F.3.6, operating on whole rows.
struct VerticalFilter<'a> {
    coefficients: &'a mut [f32],
    width: usize,
    height: usize,
    low_first: bool,
}

impl VerticalFilter<'_> {
    #[inline(always)]
    fn scale_rows(&mut self, first_row: usize, factor: f32) {
        for row in self
            .coefficients
            .chunks_exact_mut(self.width)
            .skip(first_row)
            .step_by(2)
        {
            scale(row, factor);
        }
    }

    #[inline(always)]
    fn lift_rows(
        &mut self,
        first_row: usize,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    ) {
        let width = self.width;
        let height = self.height;

        for row in (first_row..height).step_by(2) {
            // The periodic symmetric extension (F.3.7) mirrors the columns at their first and last
            // row.
            let above = if row == 0 { 1 } else { row - 1 };
            let below = if row == height - 1 {
                height - 2
            } else {
                row + 1
            };

            let (rows_before, rest) = self.coefficients.split_at_mut(row * width);
            let (current, rows_after) = rest.split_at_mut(width);
            let neighbor = |r: usize| {
                if r < row {
                    &rows_before[r * width..][..width]
                } else {
                    &rows_after[(r - row - 1) * width..][..width]
                }
            };

            lift_samples(
                current,
                neighbor(above),
                neighbor(below),
                &f_chunk,
                &f_scalar,
            );
        }
    }
}

impl Lifting for VerticalFilter<'_> {
    #[inline(always)]
    fn num_samples(&self) -> usize {
        self.height
    }

    #[inline(always)]
    fn scale_low(&mut self, factor: f32) {
        self.scale_rows(usize::from(!self.low_first), factor);
    }

    #[inline(always)]
    fn scale_high(&mut self, factor: f32) {
        self.scale_rows(usize::from(self.low_first), factor);
    }

    #[inline(always)]
    fn lift_low(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    ) {
        self.lift_rows(usize::from(!self.low_first), f_chunk, f_scalar);
    }

    #[inline(always)]
    fn lift_high(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    ) {
        self.lift_rows(usize::from(self.low_first), f_chunk, f_scalar);
    }
}

/// One-dimensional lifting on the low-pass and high-pass samples of a signal. Every lifting
/// step has a formula for eight-sample chunks and one for the remaining samples.
trait Lifting {
    fn num_samples(&self) -> usize;

    fn scale_low(&mut self, factor: f32);

    fn scale_high(&mut self, factor: f32);

    /// Replaces each low-pass sample `s` with `f(s, left, right)`, where `left` and `right` are
    /// its neighboring high-pass samples.
    fn lift_low(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    );

    /// Replaces each high-pass sample `s` with `f(s, left, right)`, where `left` and `right` are
    /// its neighboring low-pass samples.
    fn lift_high(
        &mut self,
        f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
        f_scalar: impl Fn(f32, f32, f32) -> f32,
    );
}

/// The `1D_SR` procedure from F.3.6.
#[inline(always)]
fn filter_1d(transform: WaveletTransform, signal: &mut impl Lifting) {
    if signal.num_samples() == 1 {
        signal.scale_high(0.5);
        return;
    }

    match transform {
        WaveletTransform::Reversible53 => filter_53r(signal),
        WaveletTransform::Irreversible97 => filter_97i(signal),
    }
}

/// The 1D FILTER 5-3R procedure from F.3.8.1.
#[inline(always)]
fn filter_53r(signal: &mut impl Lifting) {
    // Equation (F-5).
    signal.lift_low(
        #[inline(always)]
        |s, left, right| s - ((left + right + 2.0) * 0.25).floor(),
        #[inline(always)]
        |s, left, right| s - math::mul_add(left + right, 0.25, 0.5).floor(),
    );

    // Equation (F-6).
    signal.lift_high(
        #[inline(always)]
        |s, left, right| s + ((left + right) * 0.5).floor(),
        #[inline(always)]
        |s, left, right| s + ((left + right) * 0.5).floor(),
    );
}

/// The 1D Filter 9-7I procedure from F.3.8.2.
#[inline(always)]
fn filter_97i(signal: &mut impl Lifting) {
    // Table F.4.
    const NEG_ALPHA: f32 = 1.586_134_3;
    const NEG_BETA: f32 = 0.052_980_117;
    const NEG_GAMMA: f32 = -0.882_911_1;
    const NEG_DELTA: f32 = -0.443_506_87;
    const KAPPA: f32 = 1.230_174_1;
    const INV_KAPPA: f32 = 1.0 / KAPPA;

    let neg_alpha = F32x8::splat(NEG_ALPHA);
    let neg_beta = F32x8::splat(NEG_BETA);
    let neg_gamma = F32x8::splat(NEG_GAMMA);
    let neg_delta = F32x8::splat(NEG_DELTA);

    signal.scale_low(KAPPA);
    signal.scale_high(INV_KAPPA);

    // Step 3.
    signal.lift_low(
        #[inline(always)]
        |s, left, right| (left + right).mul_add(neg_delta, s),
        #[inline(always)]
        |s, left, right| math::mul_add(left + right, NEG_DELTA, s),
    );

    // Step 4.
    signal.lift_high(
        #[inline(always)]
        |s, left, right| (left + right).mul_add(neg_gamma, s),
        #[inline(always)]
        |s, left, right| math::mul_add(left + right, NEG_GAMMA, s),
    );

    // Step 5.
    signal.lift_low(
        #[inline(always)]
        |s, left, right| (left + right).mul_add(neg_beta, s),
        #[inline(always)]
        |s, left, right| math::mul_add(left + right, NEG_BETA, s),
    );

    // Step 6.
    signal.lift_high(
        #[inline(always)]
        |s, left, right| (left + right).mul_add(neg_alpha, s),
        #[inline(always)]
        |s, left, right| math::mul_add(left + right, NEG_ALPHA, s),
    );
}

#[inline(always)]
fn lift_samples(
    target: &mut [f32],
    left: &[f32],
    right: &[f32],
    f_chunk: impl Fn(F32x8, F32x8, F32x8) -> F32x8,
    f_scalar: impl Fn(f32, f32, f32) -> f32,
) {
    let (target_chunks, target_rest) = target.as_chunks_mut::<LANES>();
    let (left_chunks, left_rest) = left.as_chunks::<LANES>();
    let (right_chunks, right_rest) = right.as_chunks::<LANES>();

    for ((t, l), r) in target_chunks.iter_mut().zip(left_chunks).zip(right_chunks) {
        let s = F32x8::from_slice(t);
        let l = F32x8::from_slice(l);
        let r = F32x8::from_slice(r);
        f_chunk(s, l, r).store(t);
    }

    for ((t, l), r) in target_rest.iter_mut().zip(left_rest).zip(right_rest) {
        *t = f_scalar(*t, *l, *r);
    }
}

#[inline(always)]
fn scale(samples: &mut [f32], factor: f32) {
    let factor_chunk = F32x8::splat(factor);
    let (chunks, rest) = samples.as_chunks_mut::<LANES>();

    for chunk in chunks {
        (F32x8::from_slice(chunk) * factor_chunk).store(chunk);
    }

    for sample in rest {
        *sample *= factor;
    }
}
