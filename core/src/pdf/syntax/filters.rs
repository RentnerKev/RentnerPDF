//! Materialize the non-image PDF filters used for cross-references, object
//! streams and page content. Image resource streams stay encoded on import.

use std::borrow::Cow;

use super::decode::{Filter, Params, lzw_bytes};
use super::lexer::is_white;
use super::object::hex;

pub(crate) fn decode(raw: &[u8], chain: &[(Filter, Params)]) -> Option<Vec<u8>> {
    // Image data stays encoded. Expanding what comes before its filter would
    // be work that no measurement covers.
    if chain.len() > 32 || chain.iter().any(|&(filter, _)| filter == Filter::Image) {
        return None;
    }
    let mut bytes = Cow::Borrowed(raw);
    for (index, &(filter, params)) in chain.iter().enumerate() {
        if index == 0 && filter == Filter::Crypt {
            continue;
        }
        bytes = Cow::Owned(stage(&bytes, filter, params)?);
    }
    Some(bytes.into_owned())
}

/// Decode one non-image PDF filter, validating predictor dimensions before allocation.
pub fn stage(bytes: &[u8], filter: Filter, params: Params) -> Option<Vec<u8>> {
    match filter {
        Filter::AsciiHex => hex(bytes.split(|&b| b == b'>').next()?),
        Filter::Ascii85 => ascii85(bytes),
        Filter::RunLength => run_length(bytes),
        Filter::Lzw => predictor(lzw_bytes(bytes, params.early_change)?, params),
        Filter::Flate => {
            let mut out = Vec::new();
            crate::deflate::inflate_pdf_compat(bytes, |chunk| {
                out.try_reserve(chunk.len())?;
                out.extend_from_slice(chunk);
                Ok::<_, std::collections::TryReserveError>(())
            })
            .ok()?;
            predictor(out, params)
        }
        Filter::Crypt | Filter::Image => None,
    }
}

fn ascii85(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut digits = [84u8; 5];
    let mut count = 0;
    for &byte in bytes
        .iter()
        .filter(|&&b| !is_white(b))
        .chain(std::iter::once(&b'~'))
    {
        match byte {
            b'!'..=b'u' => {
                digits[count] = byte - b'!';
                count += 1;
                if count < 5 {
                    continue;
                }
            }
            b'z' | b'~' if count != 1 => {}
            _ => return None,
        }
        if count > 0 {
            let value = digits
                .iter()
                .try_fold(0u32, |v, &d| v.checked_mul(85)?.checked_add(u32::from(d)))?;
            out.extend_from_slice(&value.to_be_bytes()[..count - 1]);
            digits.fill(84);
            count = 0;
        }
        if byte == b'~' {
            break;
        }
        if byte == b'z' {
            out.extend_from_slice(&[0; 4]);
        }
    }
    Some(out)
}

fn run_length(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let (&lead, rest) = input.split_first()?;
        match lead {
            128 => break,
            0..=127 => {
                let Some((literal, tail)) = rest.split_at_checked(usize::from(lead) + 1) else {
                    break;
                };
                out.extend_from_slice(literal);
                input = tail;
            }
            _ => {
                let (&byte, tail) = rest.split_first()?;
                let count = 257 - usize::from(lead);
                out.try_reserve(count).ok()?;
                out.resize(out.len().checked_add(count)?, byte);
                input = tail;
            }
        }
    }
    Some(out)
}

fn predictor(mut input: Vec<u8>, params: Params) -> Option<Vec<u8>> {
    if params.predictor == 1 {
        return Some(input);
    }
    let row = params.predictor_row()?;
    if !matches!(params.bits, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    if params.predictor < 10 {
        input.truncate(input.len() / row * row);
        if params.predictor == 2 {
            for line in input.chunks_exact_mut(row) {
                tiff_row(line, params)?;
            }
        }
        return Some(input);
    }

    let stride = (usize::from(params.colors) * usize::from(params.bits)).div_ceil(8);
    let mut output = Vec::with_capacity(input.len() / (row + 1) * row);
    for encoded in input.chunks_exact(row + 1) {
        let start = output.len();
        for (x, &value) in encoded[1..].iter().enumerate() {
            let left = if x >= stride {
                output[start + x - stride]
            } else {
                0
            };
            let up = if start >= row {
                output[start - row + x]
            } else {
                0
            };
            let upper_left = if start >= row && x >= stride {
                output[start - row + x - stride]
            } else {
                0
            };
            let add = match encoded[0] {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, upper_left),
                _ => 0,
            };
            output.push(value.wrapping_add(add));
        }
    }
    Some(output)
}

fn paeth(left: u8, up: u8, diagonal: u8) -> u8 {
    let predicted = i32::from(left) + i32::from(up) - i32::from(diagonal);
    [left, up, diagonal]
        .into_iter()
        .min_by_key(|&v| (predicted - i32::from(v)).abs())
        .unwrap_or(left)
}

fn tiff_row(line: &mut [u8], params: Params) -> Option<()> {
    let channels = usize::from(params.colors);
    let bits = usize::from(params.bits);
    let samples = params.columns.checked_mul(channels)?;
    for sample in channels..samples {
        let bit = sample.checked_mul(bits)?;
        let prior = (sample - channels) * bits;
        if bits == 16 {
            let old = u16::from_be_bytes(line.get(prior / 8..prior / 8 + 2)?.try_into().ok()?);
            let pair = line.get_mut(bit / 8..bit / 8 + 2)?;
            let value = u16::from_be_bytes([pair[0], pair[1]]).wrapping_add(old);
            pair.copy_from_slice(&value.to_be_bytes());
        } else {
            let mask = ((1u16 << bits) - 1) as u8;
            let shift = 8 - bits - bit % 8;
            let old = (line[prior / 8] >> (8 - bits - prior % 8)) & mask;
            let packed = &mut line[bit / 8];
            let value = ((*packed >> shift) & mask).wrapping_add(old) & mask;
            *packed = (*packed & !(mask << shift)) | (value << shift);
        }
    }
    Some(())
}
