//! The operand stack of DICTs and charstrings.
//!
//! The stack keeps read-fonts' representation: a fixed array of raw values
//! and flags that mark fixed-point values. Clearing it only resets the top,
//! and reads past the top see the values left there before, as FreeType's
//! and read-fonts' do; malformed fonts depend on that.

use super::Error;
use super::blend::BlendState;
use super::fixed::Fixed;

/// "Operators in Top DICT, Font DICTs, Private DICTs and CharStrings may be
/// preceded by up to a maximum of 513 operands."
const MAX_STACK: usize = 513;

/// A 32-bit integer or a 16.16 fixed-point number.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Number {
    I32(i32),
    Fixed(Fixed),
}

impl From<i32> for Number {
    fn from(value: i32) -> Self {
        Self::I32(value)
    }
}

impl From<Fixed> for Number {
    fn from(value: Fixed) -> Self {
        Self::Fixed(value)
    }
}

pub(crate) struct Stack {
    values: [i32; MAX_STACK],
    value_is_fixed: [bool; MAX_STACK],
    top: usize,
}

impl Stack {
    pub(crate) fn new() -> Self {
        Self {
            values: [0; MAX_STACK],
            value_is_fixed: [false; MAX_STACK],
            top: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.top == 0
    }

    pub(crate) fn len(&self) -> usize {
        self.top
    }

    /// Whether the number of operands is odd, which marks a glyph width at
    /// the bottom for some charstring operators.
    pub(crate) fn len_is_odd(&self) -> bool {
        self.top & 1 != 0
    }

    pub(crate) fn clear(&mut self) {
        self.top = 0;
    }

    /// Swaps the top two operands.
    pub(crate) fn exch(&mut self) -> Result<(), Error> {
        if self.top < 2 {
            return Err(Error::StackUnderflow);
        }
        let a = self.top - 1;
        self.values.swap(a, a - 1);
        self.value_is_fixed.swap(a, a - 1);
        Ok(())
    }

    pub(crate) fn push(&mut self, number: impl Into<Number>) -> Result<(), Error> {
        let (value, is_fixed) = match number.into() {
            Number::I32(value) => (value, false),
            Number::Fixed(value) => (value.to_bits(), true),
        };
        let (Some(slot), Some(flag)) = (
            self.values.get_mut(self.top),
            self.value_is_fixed.get_mut(self.top),
        ) else {
            return Err(Error::StackOverflow);
        };
        *slot = value;
        *flag = is_fixed;
        self.top += 1;
        Ok(())
    }

    /// Replaces the operand at `index`, which must be below the top.
    pub(crate) fn set(&mut self, index: usize, value: Fixed) -> Result<(), Error> {
        if index >= self.top {
            return Err(Error::StackOverflow);
        }
        if let (Some(slot), Some(flag)) = (
            self.values.get_mut(index),
            self.value_is_fixed.get_mut(index),
        ) {
            *slot = value.to_bits();
            *flag = true;
        }
        Ok(())
    }

    /// Drops `n` operands, or all of them.
    pub(crate) fn drop(&mut self, n: usize) {
        self.top = self.top.saturating_sub(n);
    }

    fn raw(&self, index: usize) -> Option<(i32, bool)> {
        Some((*self.values.get(index)?, *self.value_is_fixed.get(index)?))
    }

    /// The integer at `index`, which may lie above the top; 0 past the end
    /// of the array, as FreeType reads it.
    pub(crate) fn get_i32(&self, index: usize) -> Result<i32, Error> {
        match self.raw(index) {
            None => Ok(0),
            // FreeType refuses a fixed-point value here rather than converting it.
            Some((_, true)) => Err(Error::ExpectedI32StackEntry(index)),
            Some((value, false)) => Ok(value),
        }
    }

    /// The number at `index` as fixed-point; integers are converted.
    pub(crate) fn get_fixed(&self, index: usize) -> Fixed {
        match self.raw(index) {
            None => Fixed::ZERO,
            Some((value, true)) => Fixed::from_bits(value),
            Some((value, false)) => Fixed::from_i32(value),
        }
    }

    pub(crate) fn pop_i32(&mut self) -> Result<i32, Error> {
        let index = self.pop();
        self.get_i32(index)
    }

    pub(crate) fn pop_fixed(&mut self) -> Fixed {
        let index = self.pop();
        self.get_fixed(index)
    }

    /// `N` numbers from `first` up to the top, padded with zeros.
    pub(crate) fn fixed_array<const N: usize>(&self, first: usize) -> [Fixed; N] {
        let mut result = [Fixed::ZERO; N];
        let end = first.saturating_add(N).min(self.top);
        for (index, value) in (first.min(self.top)..end).zip(&mut result) {
            *value = self.get_fixed(index);
        }
        result
    }

    /// Decodes delta-encoded operands with a wrapping prefix sum, as
    /// FreeType does; they all become fixed-point.
    pub(crate) fn apply_delta_prefix_sum(&mut self) {
        if self.top > 1 {
            let mut sum = Fixed::ZERO;
            for index in 0..self.top {
                sum += self.get_fixed(index);
                if let (Some(slot), Some(flag)) = (
                    self.values.get_mut(index),
                    self.value_is_fixed.get_mut(index),
                ) {
                    *slot = sum.to_bits();
                    *flag = true;
                }
            }
        }
    }

    /// Replaces the top block of bases and per-region deltas with the
    /// blended values. Operands below the block are left on the stack.
    pub(super) fn apply_blend(&mut self, blend: &BlendState<'_>) -> Result<(), Error> {
        let count = self.pop_i32()? as usize;
        let regions = blend.region_count();
        if count > self.len() {
            return Err(Error::StackUnderflow);
        }
        let start = self
            .len()
            .checked_sub(count * (regions + 1))
            .ok_or(Error::StackUnderflow)?;
        if count == 0 {
            return Ok(());
        }
        let deltas = start + count;
        for item in start..self.len() {
            self.set(item, self.get_fixed(item))?;
        }
        for region in 0..regions {
            let scalar = blend.scalar(region)?;
            if scalar == Fixed::ZERO {
                continue;
            }
            for item in 0..count {
                let delta = self.get_fixed(deltas + item * regions + region);
                let index = start + item;
                self.set(index, self.get_fixed(index) + delta * scalar)?;
            }
        }
        self.top = deltas;
        Ok(())
    }

    /// Replaces the top two operands with their quotient.
    ///
    /// Type 1 charstrings may hold integers beyond 32000, which FreeType
    /// divides as fixed-point bits.
    pub(crate) fn div(&mut self, is_type1: bool) -> Result<(), Error> {
        let b = self.pop();
        let a = self.pop();
        let a_is_fixed = self.raw(a).is_some_and(|(_, is_fixed)| is_fixed);
        let (a, b) = if a_is_fixed {
            (self.get_fixed(a), self.get_fixed(b))
        } else {
            let a_value = self.get_i32(a)?;
            if is_type1 && !(-32000..=32000).contains(&a_value) {
                (
                    Fixed::from_bits(a_value),
                    Fixed::from_bits(self.get_i32(b)?),
                )
            } else {
                (self.get_fixed(a), self.get_fixed(b))
            }
        };
        self.push(a / b)
    }

    /// Pops the top index; with an empty stack, the bottom slot is read again.
    fn pop(&mut self) -> usize {
        if self.top > 0 {
            self.top -= 1;
        }
        self.top
    }
}
