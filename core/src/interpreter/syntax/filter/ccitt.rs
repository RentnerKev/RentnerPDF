use crate::interpreter::codec::ccitt::{
    self, DecodeError, DecodeSettings, Decoder, EncodingMode, fill_short,
};
use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::dict::keys::{
    BLACK_IS_1, COLUMNS, ENCODED_BYTE_ALIGN, END_OF_BLOCK, END_OF_LINE, K, ROWS,
};
use crate::interpreter::syntax::object::stream::{
    FilterResult, ImageColorSpace, ImageData, ImageDecodeParams,
};
use std::borrow::Cow;
use std::ops::Range;

/// The most pixels a decoded image may have: 2^30, so at most 1 GiB at 8 bits per pixel, the
/// memory limit of the JBIG2 decoder as well. An A4 page at 600 dpi has 35 million pixels and
/// an A0 scan at 600 dpi about 560 million, so real fax pages and large-format scans fit.
///
/// Upstream has no limit: it allocates `Columns` × `Rows` up front, and without a row count
/// one bit per row of `Columns` pixels lets the output grow without bound.
const MAX_PIXELS: u64 = 1 << 30;

pub(crate) fn decode(
    data: &[u8],
    params: &Dict<'_>,
    image_params: &ImageDecodeParams,
) -> Option<FilterResult<'static>> {
    decode_with_limit(data, params, image_params, MAX_PIXELS)
}

fn decode_with_limit(
    data: &[u8],
    params: &Dict<'_>,
    image_params: &ImageDecodeParams,
    max_pixels: u64,
) -> Option<FilterResult<'static>> {
    let k = params.get::<i32>(K).unwrap_or(0);

    // `Columns` is a width in pixels (ISO 32000-2, 7.4.6). As a `u32`, out-of-range values
    // fall back to the default on every target; upstream reads a `usize` and truncates it on
    // 64-bit targets. Zero columns hold no image (upstream returns an empty one), and one row
    // must fit the limit.
    let columns = params.get::<u32>(COLUMNS).unwrap_or(1728);

    if columns == 0 || u64::from(columns) > max_pixels {
        return None;
    }

    // `Rows` should match the height of the image, but in case it doesn't,
    // the image height takes precedence (as in other viewers).
    let rows = if image_params.height > 0 {
        image_params.height
    } else {
        params.get::<u32>(ROWS).unwrap_or(0)
    };

    // A known height is allocated up front, so it must fit the limit as a whole. Otherwise
    // the decoder takes rows until the limit.
    let max_rows = if rows > 0 {
        if u64::from(columns) * u64::from(rows) > max_pixels {
            return None;
        }

        rows
    } else {
        u32::try_from(max_pixels / u64::from(columns)).unwrap_or(u32::MAX)
    };

    let settings = DecodeSettings {
        columns,
        rows,
        end_of_block: params.get::<bool>(END_OF_BLOCK).unwrap_or(true),
        end_of_line: params.get::<bool>(END_OF_LINE).unwrap_or(false),
        rows_are_byte_aligned: params.get::<bool>(ENCODED_BYTE_ALIGN).unwrap_or(false),
        encoding: if k < 0 {
            EncodingMode::Group4
        } else if k == 0 {
            EncodingMode::Group3_1D
        } else {
            EncodingMode::Group3_2D
        },
    };
    // The value that pixels which are white in the encoding are written as.
    let white: u8 = if params.get::<bool>(BLACK_IS_1).unwrap_or(false) {
        0x00
    } else {
        0xFF
    };

    // Whenever possible (if we don't have an indexed color space), we convert
    // the data as 8-bit instead of 1-bit, so that it can be easier converted
    // into an RGBA8 image.
    let (decoded, bpc, height) = if image_params.is_indexed {
        let stride = usize::try_from(columns.div_ceil(8)).ok()?;
        let last_byte_mask = 0xFF_u8 << ((8 - columns % 8) % 8);
        let mut decoder = BitPackDecoder {
            output: Output::new(stride, white, rows, max_rows)?,
            columns,
            last_byte_mask,
        };
        let result = ccitt::decode(data, &mut decoder, &settings);
        let decoded_rows = decoder.output.rows;
        let (mut decoded, height) = decoder.output.finish(&result, rows)?;

        // Missing rows of a known height get the zero padding bits of decoded rows.
        for row in decoded.chunks_exact_mut(stride).skip(decoded_rows as usize) {
            if let Some(last) = row.last_mut() {
                *last &= last_byte_mask;
            }
        }

        (decoded, 1, height)
    } else {
        let row_len = usize::try_from(columns).ok()?;
        let mut decoder = Luma8Decoder {
            output: Output::new(row_len, white, rows, max_rows)?,
            columns,
        };
        let result = ccitt::decode(data, &mut decoder, &settings);
        let (decoded, height) = decoder.output.finish(&result, rows)?;

        (decoded, 8, height)
    };

    Some(FilterResult {
        data: Cow::Owned(decoded),
        image_data: Some(ImageData {
            alpha: None,
            color_space: Some(ImageColorSpace::Gray),
            bits_per_component: bpc,
            width: columns,
            height,
        }),
    })
}

/// The decoded image as rows of `row_len` bytes, prefilled with white.
struct Output {
    data: Vec<u8>,
    row_len: usize,
    white: u8,
    /// The rows decoded so far.
    rows: u32,
    max_rows: u32,
    /// Whether a row was dropped, as its memory could not be allocated or it was past
    /// `max_rows`.
    failed: bool,
}

impl Output {
    /// An output for up to `max_rows` rows. A known height (`rows > 0`) is allocated and
    /// filled with white at once; otherwise the output grows with the decoded rows.
    fn new(row_len: usize, white: u8, rows: u32, max_rows: u32) -> Option<Self> {
        let mut data = Vec::new();

        if rows > 0 {
            let len = row_len.checked_mul(usize::try_from(rows).ok()?)?;
            data.try_reserve_exact(len).ok()?;
            data.resize(len, white);
        }

        Some(Self {
            data,
            row_len,
            white,
            rows: 0,
            max_rows,
            failed: false,
        })
    }

    fn is_full(&self) -> bool {
        self.failed || self.rows >= self.max_rows
    }

    /// The next row, prefilled with white, or `None` once no further row fits.
    fn next_row(&mut self) -> Option<&mut [u8]> {
        let Some(range) = self.grow() else {
            self.failed = true;
            return None;
        };

        self.rows += 1;
        self.data.get_mut(range)
    }

    // Makes room for the next row and returns its range.
    fn grow(&mut self) -> Option<Range<usize>> {
        if self.rows >= self.max_rows {
            return None;
        }

        let start = usize::try_from(self.rows).ok()?.checked_mul(self.row_len)?;
        let end = start.checked_add(self.row_len)?;

        if self.data.len() < end {
            if self.data.capacity() < end {
                // Grow geometrically, but never past the limit.
                let max_len = usize::try_from(self.max_rows)
                    .ok()?
                    .checked_mul(self.row_len)?;
                let target = self.data.capacity().saturating_mul(2).min(max_len).max(end);
                self.data.try_reserve_exact(target - self.data.len()).ok()?;
            }

            self.data.resize(end, self.white);
        }

        Some(start..end)
    }

    /// The image data and its height: `rows` if the height is known, with white rows for those
    /// the data lacks, otherwise the number of decoded rows.
    ///
    /// Like upstream, a decoding error keeps the rows decoded until then (0001763.pdf). Unlike
    /// upstream, both pixel formats return the same rows: upstream drops the missing rows of a
    /// known height in the 1-bit format and after errors, but still reports the full height.
    /// No decoded row (upstream returns an empty or all-white image), a dropped row or the
    /// limit leave no image.
    fn finish(self, result: &ccitt::Result<usize>, rows: u32) -> Option<(Vec<u8>, u32)> {
        if self.failed || self.rows == 0 || matches!(result, Err(DecodeError::LimitExceeded)) {
            return None;
        }

        let height = if rows > 0 { rows } else { self.rows };

        Some((self.data, height))
    }
}

/// Writes rows with 1 bit per pixel, each starting at a byte boundary.
struct BitPackDecoder {
    output: Output,
    columns: u32,
    /// The bits of the last byte in a row that belong to the image.
    last_byte_mask: u8,
}

impl Decoder for BitPackDecoder {
    fn push_row(&mut self, changes: &[u32]) {
        let black = !self.output.white;
        let Some(row) = self.output.next_row() else {
            return;
        };

        // The row is prefilled with white, so flipping the bits of a
        // span turns it black.
        for (start, end) in black_spans(changes, self.columns) {
            let (first, last) = (start / 8, (end - 1) / 8);
            let first_mask = 0xFF_u8 >> (start % 8);
            let last_mask = 0xFF_u8 << (7 - (end - 1) % 8);

            if first == last {
                row[first] ^= first_mask & last_mask;
            } else {
                row[first] ^= first_mask;
                fill_short(&mut row[first + 1..last], black);
                row[last] ^= last_mask;
            }
        }

        if let Some(last) = row.last_mut() {
            *last &= self.last_byte_mask;
        }
    }

    fn is_full(&self) -> bool {
        self.output.is_full()
    }
}

/// Writes rows with 8 bits per pixel.
struct Luma8Decoder {
    output: Output,
    columns: u32,
}

impl Decoder for Luma8Decoder {
    fn push_row(&mut self, changes: &[u32]) {
        let black = !self.output.white;
        let Some(row) = self.output.next_row() else {
            return;
        };

        for (start, end) in black_spans(changes, self.columns) {
            fill_short(&mut row[start..end], black);
        }
    }

    fn is_full(&self) -> bool {
        self.output.is_full()
    }
}

fn black_spans(changes: &[u32], columns: u32) -> impl Iterator<Item = (usize, usize)> + '_ {
    changes.chunks(2).map(move |span| {
        let end = span.get(1).copied().unwrap_or(columns);
        (span[0] as usize, end as usize)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
