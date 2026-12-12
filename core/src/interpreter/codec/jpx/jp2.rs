//! The JP2 file format (ISO/IEC 15444-1, Annex I), adapted from `hayro-jpeg2000`'s `jp2`
//! module.
//!
//! A JP2 file is a sequence of boxes. The decoder reads the signature and file type boxes,
//! the image description in the JP2 header box and the contiguous codestream; it skips all
//! other boxes. Malformed boxes are handled as leniently as upstream does without `strict`.

use crate::interpreter::codec::jpx::error::{FormatError, Result, bail};
use crate::interpreter::codec::jpx::jp2::r#box::{FILE_TYPE, JP2_SIGNATURE};
use crate::interpreter::codec::jpx::jp2::cdef::ChannelDefinitionBox;
use crate::interpreter::codec::jpx::jp2::colr::ColorSpecificationBox;
use crate::interpreter::codec::jpx::jp2::pclr::PaletteBox;
use crate::interpreter::codec::jpx::reader::BitReader;
use crate::interpreter::codec::jpx::{Image, resolve_alpha_and_color_space};

pub(crate) mod r#box;
pub(crate) mod cdef;
pub(crate) mod cmap;
pub(crate) mod colr;
pub(crate) mod icc;
pub(crate) mod pclr;

#[derive(Debug, Clone, Default)]
pub(crate) struct ImageBoxes {
    pub(crate) color_specification: Option<ColorSpecificationBox>,
    pub(crate) channel_definition: Option<ChannelDefinitionBox>,
    pub(crate) palette: Option<PaletteBox>,
}

/// Parse a JP2 file and the main header of its codestream.
pub(crate) fn parse(data: &[u8], mut target_resolution: Option<(u32, u32)>) -> Result<Image<'_>> {
    let mut reader = BitReader::new(data);
    let signature_box = r#box::read(&mut reader).ok_or(FormatError::InvalidBox)?;

    if signature_box.box_type != JP2_SIGNATURE {
        bail!(FormatError::InvalidSignature);
    }

    let file_type_box = r#box::read(&mut reader).ok_or(FormatError::InvalidBox)?;

    if file_type_box.box_type != FILE_TYPE {
        bail!(FormatError::InvalidFileType);
    }

    let mut image_boxes: Option<ImageBoxes> = None;
    let mut parsed_codestream = None;

    // Read boxes until we find the JP2 Header box
    while !reader.at_end() {
        let Some(current_box) = r#box::read(&mut reader) else {
            break;
        };

        match current_box.box_type {
            r#box::JP2_HEADER => {
                let mut boxes = ImageBoxes::default();

                let mut jp2h_reader = BitReader::new(current_box.data);

                // Read child boxes within JP2 Header box
                while !jp2h_reader.at_end() {
                    let child_box = r#box::read(&mut jp2h_reader).ok_or(FormatError::InvalidBox)?;

                    match child_box.box_type {
                        r#box::CHANNEL_DEFINITION => {
                            // A malformed channel definition is ignored, so the default
                            // channel configuration applies.
                            let _ = cdef::parse(&mut boxes, child_box.data);
                        }
                        r#box::COLOUR_SPECIFICATION => {
                            colr::parse(&mut boxes, child_box.data)?;
                        }
                        r#box::PALETTE => {
                            // A malformed palette is ignored.
                            let _ = pclr::parse(&mut boxes, child_box.data);

                            // Reduced-resolution decoding would corrupt palette indices.
                            target_resolution = None;
                        }
                        r#box::COMPONENT_MAPPING => {
                            // The mapping only matters for resolving palette indices, which
                            // the decoder leaves to the PDF; a malformed box still fails.
                            cmap::parse(child_box.data)?;
                        }
                        _ => {}
                    }
                }

                image_boxes = Some(boxes);
            }
            r#box::CONTIGUOUS_CODESTREAM => {
                parsed_codestream = Some(crate::interpreter::codec::jpx::j2c::parse_raw(
                    current_box.data,
                    target_resolution,
                )?);
            }
            _ => {}
        }
    }

    let mut image_boxes = image_boxes.ok_or(FormatError::InvalidBox)?;
    let parsed_codestream = parsed_codestream.ok_or(FormatError::MissingCodestream)?;

    let (color_space, has_alpha) =
        resolve_alpha_and_color_space(&mut image_boxes, &parsed_codestream.header)?;

    Ok(Image {
        codestream: parsed_codestream.data,
        header: parsed_codestream.header,
        boxes: image_boxes,
        color_space,
        has_alpha,
    })
}
