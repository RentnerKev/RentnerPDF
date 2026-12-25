//! The coefficients of a code block, their decoding state and their neighbors.

// We only allow 31 bit planes because we need one bit for the sign.
pub(crate) const BITPLANE_BIT_SIZE: u32 = size_of::<u32>() as u32 * 8 - 1;

const SIGNIFICANCE_SHIFT: u8 = 7;
const HAS_MAGNITUDE_REFINEMENT_SHIFT: u8 = 6;
const HAS_ZERO_CODING_SHIFT: u8 = 5;
const DECODED_BIT_POSITION_MASK: u8 = 0x1f;
const CLEANUP_SKIP_MASK: u8 = (1 << SIGNIFICANCE_SHIFT) | (1 << HAS_ZERO_CODING_SHIFT);
const REFINEMENT_PASS_MASK: u8 = (1 << SIGNIFICANCE_SHIFT) | (1 << HAS_ZERO_CODING_SHIFT);

/// Bit-packed coefficient state:
/// - Bit 7: significance state (set when first non-zero bit is encountered)
/// - Bit 6: has had magnitude refinement pass
/// - Bit 5: zero coded in current bitplane's significance propagation pass
/// - Bits 0-4: position of the least significant decoded magnitude bit
#[derive(Default, Copy, Clone)]
pub(crate) struct CoefficientState(u8);

impl CoefficientState {
    #[inline(always)]
    pub(super) fn set_significant(&mut self) {
        self.0 |= 1_u8 << SIGNIFICANCE_SHIFT;
    }

    #[inline(always)]
    pub(super) fn set_zero_coded(&mut self, value: u8) {
        debug_assert!(value < 2);

        self.0 &= !(1_u8 << HAS_ZERO_CODING_SHIFT);
        self.0 |= value << HAS_ZERO_CODING_SHIFT;
    }

    #[inline(always)]
    pub(super) fn set_magnitude_refined(&mut self) {
        self.0 |= 1_u8 << HAS_MAGNITUDE_REFINEMENT_SHIFT;
    }

    #[inline(always)]
    pub(super) fn set_decoded_bit_position(&mut self, position: u8) {
        debug_assert!(position <= DECODED_BIT_POSITION_MASK);

        self.0 = (self.0 & !DECODED_BIT_POSITION_MASK) | position;
    }

    #[inline(always)]
    fn decoded_bit_position(&self) -> u8 {
        self.0 & DECODED_BIT_POSITION_MASK
    }

    #[inline(always)]
    pub(super) fn is_significant(&self) -> bool {
        self.significance() == 1
    }

    #[inline(always)]
    fn significance(&self) -> u8 {
        (self.0 >> SIGNIFICANCE_SHIFT) & 1
    }

    #[inline(always)]
    pub(super) fn magnitude_refinement(&self) -> u8 {
        (self.0 >> HAS_MAGNITUDE_REFINEMENT_SHIFT) & 1
    }

    #[inline(always)]
    pub(super) fn should_decode_cleanup(&self) -> bool {
        // Checks that it's not significant and not zero-coded.
        self.0 & CLEANUP_SKIP_MASK == 0
    }

    #[inline(always)]
    pub(super) fn should_decode_refinement(&self) -> bool {
        // Checks that it's significant and not zero-coded.
        self.0 & REFINEMENT_PASS_MASK == 1 << SIGNIFICANCE_SHIFT
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct Coefficient(u32);

impl Coefficient {
    pub(crate) fn reconstructed(
        &self,
        state: &CoefficientState,
        irreversible: bool,
        roi_shift: u8,
    ) -> f32 {
        let mut magnitude = self.0 & !0x80000000;
        let mut bit_position = state.decoded_bit_position();

        // See H.1: The encoder scaled up the coefficients of the region of
        // interest such that they are the only ones that are at least 2^s.
        let roi_magnitude = magnitude.checked_shr(roi_shift as u32).unwrap_or(0);
        if roi_magnitude != 0 {
            magnitude = roi_magnitude;
            bit_position = bit_position.saturating_sub(roi_shift);
        }

        let mut magnitude = magnitude as i32;
        // Map sign (0 for positive, 1 for negative) to 1, -1.
        magnitude *= 1 - 2 * (self.sign() as i32);

        // See Formulas E-6 to E-8: Apply the reconstruction midpoint unless a
        // reversible coefficient has been fully decoded, in which case it is exact.
        if magnitude != 0 && (irreversible || bit_position != 0) {
            let offset = 0.5 * (1_u32 << bit_position) as f32;
            return magnitude as f32 + if magnitude > 0 { offset } else { -offset };
        }

        magnitude as f32
    }

    pub(super) fn set_sign(&mut self, sign: u8) {
        self.0 |= (sign as u32) << 31;
    }

    pub(super) fn sign(&self) -> u32 {
        (self.0 >> 31) & 1
    }

    pub(super) fn push_bit_at(&mut self, bit: u32, position: u8) {
        self.0 |= bit << position;
    }
}

pub(super) const COEFFICIENTS_PADDING: u32 = 1;

// Direct neighbors occupy the even bits so they can be masked in one step.
#[derive(Default, Copy, Clone)]
pub(super) struct NeighborSignificances(pub(super) u8);

impl NeighborSignificances {
    pub(super) fn set_top_left(&mut self) {
        self.0 |= 1 << 7;
    }

    pub(super) fn set_top(&mut self) {
        self.0 |= 1 << 6;
    }

    pub(super) fn set_top_right(&mut self) {
        self.0 |= 1 << 5;
    }

    pub(super) fn set_left(&mut self) {
        self.0 |= 1 << 4;
    }

    pub(super) fn set_bottom_left(&mut self) {
        self.0 |= 1 << 3;
    }

    pub(super) fn set_right(&mut self) {
        self.0 |= 1 << 2;
    }

    pub(super) fn set_bottom_right(&mut self) {
        self.0 |= 1 << 1;
    }

    pub(super) fn set_bottom(&mut self) {
        self.0 |= 1;
    }

    pub(super) fn all(&self) -> u8 {
        self.0
    }

    // Needed for vertically causal context.
    pub(super) fn all_without_bottom(&self) -> u8 {
        self.0 & 0b11110100
    }
}

#[derive(Default, Copy, Clone, Debug)]
pub(super) struct Position {
    // Offset by `COEFFICIENTS_PADDING`.
    pub(super) index_x: u32,
    pub(super) index_y: u32,
}

impl Position {
    pub(super) fn new(x: u32, y: u32) -> Self {
        Self {
            index_x: x + COEFFICIENTS_PADDING,
            index_y: y + COEFFICIENTS_PADDING,
        }
    }

    pub(super) fn new_index(x: u32, y: u32) -> Self {
        Self {
            index_x: x,
            index_y: y,
        }
    }

    pub(super) fn left(&self) -> Self {
        Self::new_index(self.index_x - 1, self.index_y)
    }

    pub(super) fn right(&self) -> Self {
        Self::new_index(self.index_x + 1, self.index_y)
    }

    pub(super) fn top(&self) -> Self {
        Self::new_index(self.index_x, self.index_y - 1)
    }

    pub(super) fn bottom(&self) -> Self {
        Self::new_index(self.index_x, self.index_y + 1)
    }

    pub(super) fn top_left(&self) -> Self {
        Self::new_index(self.index_x - 1, self.index_y - 1)
    }

    pub(super) fn top_right(&self) -> Self {
        Self::new_index(self.index_x + 1, self.index_y - 1)
    }

    pub(super) fn bottom_left(&self) -> Self {
        Self::new_index(self.index_x - 1, self.index_y + 1)
    }

    pub(super) fn bottom_right(&self) -> Self {
        Self::new_index(self.index_x + 1, self.index_y + 1)
    }

    pub(super) fn real_y(&self) -> u32 {
        self.index_y - 1
    }

    pub(super) fn index(&self, padded_width: u32) -> usize {
        self.index_x as usize + self.index_y as usize * padded_width as usize
    }
}
