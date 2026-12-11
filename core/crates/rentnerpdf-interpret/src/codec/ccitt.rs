//! A decoder for CCITT fax-encoded images (`CCITTFaxDecode`).
//!
//! It implements the Group 3 (ITU-T T.4, 1D and 2D) and Group 4 (ITU-T T.6) codings of
//! bi-level images. [`decode`] reads the encoded data with the given [`DecodeSettings`] and
//! passes every decoded row as a list of color changes to a [`Decoder`], so the caller
//! chooses the pixel format. The JBIG2 decoder reuses it for MMR-coded regions.
//!
//! Adapted from `hayro-ccitt` 0.6.0 (Apache-2.0 OR MIT, Copyright (c) The Hayro Authors).
//! The port keeps its algorithm and output and drops what the PDF filters do not use:
//! `no_std` support, cancellation and the strict mode, so damaged data is always decoded
//! leniently. It deviates from upstream only where upstream can overflow or run without
//! bound; with the default [`Decoder::is_full`] it decodes the same rows:
//!
//! - A [`Decoder`] can refuse further rows with [`Decoder::is_full`], which stops decoding
//!   with [`DecodeError::LimitExceeded`]; this bounds the output of data without a row count.
//! - Bit positions are `u64`, so data beyond 512 MiB does not overflow them on 32-bit targets.
//! - The reference line search saturates instead of overflowing at `columns == u32::MAX`.
//!
//! - `bit_reader`: the buffered MSB-first bit reader.
//! - `codes`: reading run lengths, 2D modes and EOL markers.
//! - `context`: the coding line, its reference line and the 1D and 2D line decoders.
//! - `group3` and `group4`: the row loops of both codings, with EOL and EOFB handling and
//!   the recovery from damaged rows.
//! - `tables`: the lookup tables for the modified Huffman run-length codes.

mod bit_reader;
mod codes;
mod context;
mod group3;
mod group4;
mod tables;

#[cfg(test)]
mod tests;

use bit_reader::BitReader;
use context::DecoderContext;

/// Decode `data` into `decoder`, returning the number of bytes read.
pub(crate) fn decode(
    data: &[u8],
    decoder: &mut impl Decoder,
    settings: &DecodeSettings,
) -> Result<usize> {
    if settings.columns == 0 {
        return Ok(0);
    }

    let mut reader = BitReader::new(data);
    let mut ctx = DecoderContext::new(settings);

    match settings.encoding {
        EncodingMode::Group4 => group4::decode(&mut ctx, &mut reader, decoder)?,
        EncodingMode::Group3_1D => group3::decode_1d(&mut ctx, &mut reader, decoder)?,
        EncodingMode::Group3_2D => group3::decode_2d(&mut ctx, &mut reader, decoder)?,
    }

    reader.align();
    Ok(reader.byte_pos())
}

/// A sink for the rows of a CCITT image.
pub(crate) trait Decoder {
    /// Push a row as the ascending positions where its color changes, starting from white.
    fn push_row(&mut self, changes: &[u32]);

    /// Whether the sink takes no further row. It is asked before each row while the data
    /// continues; if it answers `true`, decoding stops with [`DecodeError::LimitExceeded`].
    /// The default takes every row, like upstream.
    fn is_full(&self) -> bool {
        false
    }
}

/// Fills `slice` with `value`, as the decoded rows' color spans need it.
///
/// Most spans are short, and for them a `memset` call costs more than the stores themselves.
/// Overlapping fixed-size stores cover every length up to 32.
#[inline(always)]
pub(crate) fn fill_short<T: Copy>(slice: &mut [T], value: T) {
    let len = slice.len();

    match len {
        0 => {}
        1..4 => {
            slice[0] = value;
            slice[len / 2] = value;
            slice[len - 1] = value;
        }
        4..8 => {
            slice[..4].copy_from_slice(&[value; 4]);
            slice[len - 4..].copy_from_slice(&[value; 4]);
        }
        8..16 => {
            slice[..8].copy_from_slice(&[value; 8]);
            slice[len - 8..].copy_from_slice(&[value; 8]);
        }
        16..=32 => {
            slice[..16].copy_from_slice(&[value; 16]);
            slice[len - 16..].copy_from_slice(&[value; 16]);
        }
        _ => slice.fill(value),
    }
}

/// Settings to apply during decoding.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DecodeSettings {
    /// The width of the image.
    pub(crate) columns: u32,
    /// The height of the image, or 0 to decode until an end-of-block marker or the end of data.
    pub(crate) rows: u32,
    /// Whether the stream may contain an end-of-block marker.
    pub(crate) end_of_block: bool,
    /// Whether the stream contains end-of-line markers.
    pub(crate) end_of_line: bool,
    /// Whether each row starts at a byte boundary.
    pub(crate) rows_are_byte_aligned: bool,
    /// The encoding mode used by the image.
    pub(crate) encoding: EncodingMode,
}

/// A CCITT encoding mode.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum EncodingMode {
    /// Group 4 (MMR).
    Group4,
    /// Group 3 1D (MH).
    Group3_1D,
    /// Group 3 2D (MR).
    Group3_2D,
}

/// An error that can occur during CCITT decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// Unexpected end of input while reading bits.
    UnexpectedEof,
    /// An invalid code was encountered.
    InvalidCode,
    /// Arithmetic overflow in run length or position calculation.
    Overflow,
    /// The [`Decoder`] took no further row, see [`Decoder::is_full`].
    LimitExceeded,
}

/// The result type of decoding.
pub(crate) type Result<T> = core::result::Result<T, DecodeError>;
