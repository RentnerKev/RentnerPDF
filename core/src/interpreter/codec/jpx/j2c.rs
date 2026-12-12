//! The JPEG 2000 codestream (ISO/IEC 15444-1, Annexes A to G), adapted from
//! `hayro-jpeg2000`'s `j2c` module.
//!
//! - [`codestream`]: the main header markers (SIZ, COD/COC, QCD/QCC, RGN, POC, PPM, …).
//! - [`tile`]: tile-part headers and the geometry of tiles, components and resolutions.
//! - [`build`]: the sub-bands, precincts and code-blocks of each tile.
//! - [`progression`] and [`segment`]: the packet order and the packet headers, with
//!   [`tag_tree`] for code-block inclusion and zero bitplanes.
//! - [`bitplane`]: the coefficients of each code-block, over the shared
//!   [MQ decoder](crate::interpreter::codec::mq).
//! - [`decode`]: dequantisation and storing the components; [`idwt`] and [`mct`] are the
//!   inverse wavelet and multi-component transforms.
//! - [`memory`]: the budget for everything whose size follows from header fields.

mod bitplane;
mod build;
mod codestream;
mod decode;
mod idwt;
mod mct;
mod memory;
mod progression;
mod rect;
mod segment;
mod tag_tree;
mod tile;

use super::jp2::ImageBoxes;
use super::jp2::colr::{ColorSpace, ColorSpecificationBox, EnumeratedColorspace};
use crate::interpreter::codec::jpx::error::{FormatError, MarkerError, Result, bail};
use crate::interpreter::codec::jpx::j2c::codestream::markers;
use crate::interpreter::codec::jpx::math::PaddedBuffer;
use crate::interpreter::codec::jpx::reader::BitReader;
use crate::interpreter::codec::jpx::{Image, resolve_alpha_and_color_space};

pub(crate) use codestream::Header;
pub(crate) use decode::DecoderContext;
pub(crate) use decode::decode;

pub(crate) struct ParsedCodestream<'a> {
    pub(crate) header: Header,
    pub(crate) data: &'a [u8],
}

/// Decoded data for one JPEG2000 component.
#[derive(Debug, Clone)]
pub(crate) struct ComponentData {
    pub(crate) container: PaddedBuffer,
    pub(crate) bit_depth: u8,
}

impl ComponentData {
    /// The decoded samples of this component.
    pub(crate) fn samples(&self) -> &[f32] {
        self.container.truncated()
    }
}

/// Parse a raw codestream. Its colour space has the given number of channels, plus alpha for
/// one more component, or otherwise follows from its number of components.
pub(crate) fn parse(
    stream: &[u8],
    target_resolution: Option<(u32, u32)>,
    color_channels: Option<u8>,
) -> Result<Image<'_>> {
    let parsed_codestream = parse_raw(stream, target_resolution)?;
    let header = &parsed_codestream.header;
    let mut boxes = ImageBoxes::default();

    // Three components with subsampled chroma are practically always YCbCr.
    let subsampling = |c: &codestream::ComponentInfo| {
        (
            c.size_info.horizontal_resolution,
            c.size_info.vertical_resolution,
        )
    };
    let has_subsampled_chroma = matches!(
        header.component_infos.as_slice(),
        [y, cb, cr] if {
            let (y, cb, cr) = (subsampling(y), subsampling(cb), subsampling(cr));

            cb == cr && cb != y && cb.0 >= y.0 && cb.1 >= y.1
        }
    );

    let (color_space, has_alpha) = if let Some(channels) = color_channels {
        // Upstream's `from_codestream` skips the sYCC conversion; three channels of subsampled
        // chroma are still converted here, as without a channel count.
        if channels == 3 && has_subsampled_chroma {
            boxes.color_specification = Some(ColorSpecificationBox {
                color_space: ColorSpace::Enumerated(EnumeratedColorspace::Sycc),
            });
        }

        let color_space = match channels {
            1 => crate::interpreter::codec::jpx::ColorSpace::Gray,
            3 => crate::interpreter::codec::jpx::ColorSpace::Rgb,
            4 => crate::interpreter::codec::jpx::ColorSpace::Cmyk,
            num_channels => crate::interpreter::codec::jpx::ColorSpace::Unknown { num_channels },
        };

        (
            color_space,
            header.component_infos.len() == usize::from(channels) + 1,
        )
    } else {
        let cs = if header.component_infos.len() < 3 {
            ColorSpace::Enumerated(EnumeratedColorspace::Greyscale)
        } else if has_subsampled_chroma {
            ColorSpace::Enumerated(EnumeratedColorspace::Sycc)
        } else {
            ColorSpace::Enumerated(EnumeratedColorspace::Srgb)
        };

        boxes.color_specification = Some(ColorSpecificationBox { color_space: cs });

        resolve_alpha_and_color_space(&mut boxes, &parsed_codestream.header)?
    };

    Ok(Image {
        codestream: parsed_codestream.data,
        header: parsed_codestream.header,
        boxes,
        color_space,
        has_alpha,
    })
}

/// Read the main header of a codestream; the tiles follow in `data`.
pub(crate) fn parse_raw(
    stream: &[u8],
    target_resolution: Option<(u32, u32)>,
) -> Result<ParsedCodestream<'_>> {
    let mut reader = BitReader::new(stream);

    let marker = reader.read_marker()?;
    if marker != markers::SOC {
        bail!(MarkerError::Expected("SOC"));
    }

    let header = codestream::read_header(&mut reader, target_resolution)?;
    let code_stream_data = reader.tail().ok_or(FormatError::MissingCodestream)?;

    Ok(ParsedCodestream {
        header,
        data: code_stream_data,
    })
}
