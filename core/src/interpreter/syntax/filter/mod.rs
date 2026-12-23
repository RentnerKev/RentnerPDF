//! Results from decoding filtered data streams.

pub(crate) mod ascii_hex;
mod ccitt;
mod dct;
mod images;
#[cfg(not(rentnerpdf_host_images))]
mod jbig2;
#[cfg(not(rentnerpdf_host_images))]
mod jpx;

#[cfg(feature = "viewer")]
pub(crate) use dct::decode_samples as jpeg_samples;
pub(crate) use images::*;

use crate::pdf::syntax;

use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::Name;
use crate::interpreter::syntax::object::Stream;
use crate::interpreter::syntax::object::dict::keys::*;
use crate::interpreter::syntax::object::stream::{DecodeFailure, FilterResult, ImageDecodeParams};
use core::ops::Deref;

/// A data filter.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Filter {
    /// ASCII hexadecimal encoding.
    AsciiHexDecode,
    /// ASCII base-85 encoding.
    Ascii85Decode,
    /// Lempel-Ziv-Welch (LZW) compression.
    LzwDecode,
    /// DEFLATE compression (zlib/gzip).
    FlateDecode,
    /// Run-length encoding compression.
    RunLengthDecode,
    /// CCITT Group 3 or Group 4 fax compression.
    CcittFaxDecode,
    /// JBIG2 compression for bi-level images.
    Jbig2Decode,
    /// JPEG (DCT) compression.
    DctDecode,
    /// JPEG 2000 compression.
    JpxDecode,
    /// Encryption filter.
    Crypt,
}

impl Filter {
    pub(crate) fn from_name(name: Name<'_>) -> Option<Self> {
        match name.deref() {
            ASCII_HEX_DECODE | ASCII_HEX_DECODE_ABBREVIATION => Some(Self::AsciiHexDecode),
            ASCII85_DECODE | ASCII85_DECODE_ABBREVIATION => Some(Self::Ascii85Decode),
            LZW_DECODE | LZW_DECODE_ABBREVIATION => Some(Self::LzwDecode),
            FLATE_DECODE | FLATE_DECODE_ABBREVIATION => Some(Self::FlateDecode),
            RUN_LENGTH_DECODE | RUN_LENGTH_DECODE_ABBREVIATION => Some(Self::RunLengthDecode),
            CCITTFAX_DECODE | CCITTFAX_DECODE_ABBREVIATION => Some(Self::CcittFaxDecode),
            JBIG2_DECODE => Some(Self::Jbig2Decode),
            DCT_DECODE | DCT_DECODE_ABBREVIATION => Some(Self::DctDecode),
            JPX_DECODE => Some(Self::JpxDecode),
            CRYPT => Some(Self::Crypt),
            _ => None,
        }
    }

    pub(crate) fn apply(
        &self,
        data: &[u8],
        params: &Dict<'_>,
        image_params: &ImageDecodeParams,
    ) -> Result<FilterResult<'static>, DecodeFailure> {
        match self {
            Self::AsciiHexDecode
            | Self::Ascii85Decode
            | Self::RunLengthDecode
            | Self::LzwDecode
            | Self::FlateDecode => {
                let filter = match self {
                    Self::AsciiHexDecode => syntax::Filter::AsciiHex,
                    Self::Ascii85Decode => syntax::Filter::Ascii85,
                    Self::RunLengthDecode => syntax::Filter::RunLength,
                    Self::LzwDecode => syntax::Filter::Lzw,
                    _ => syntax::Filter::Flate,
                };
                let params = syntax::FilterParams {
                    predictor: params.get(PREDICTOR).unwrap_or(1),
                    colors: params.get(COLORS).unwrap_or(1),
                    bits: params.get(BITS_PER_COMPONENT).unwrap_or(8),
                    columns: params.get(COLUMNS).unwrap_or(1),
                    early_change: params.get::<u8>(EARLY_CHANGE).is_none_or(|v| v != 0),
                };
                syntax::decode_filter(data, filter, params)
                    .map(FilterResult::from_data)
                    .ok_or(DecodeFailure::StreamDecode)
            }
            Self::DctDecode => {
                dct::decode(data, params, image_params).ok_or(DecodeFailure::ImageDecode)
            }
            Self::CcittFaxDecode => {
                ccitt::decode(data, params, image_params).ok_or(DecodeFailure::ImageDecode)
            }
            Self::Jbig2Decode => {
                let globals = params
                    .get::<Stream<'_>>(JBIG2_GLOBALS)
                    .and_then(|globals| globals.decoded_data().ok())
                    .unwrap_or_default();
                decode_image(ImageFormat::Jbig2, data, &globals, image_params)
                    .ok_or(DecodeFailure::ImageDecode)
            }
            Self::JpxDecode => decode_image(ImageFormat::Jpx, data, &[], image_params)
                .ok_or(DecodeFailure::ImageDecode),
            _ => Err(DecodeFailure::StreamDecode),
        }
    }
}
