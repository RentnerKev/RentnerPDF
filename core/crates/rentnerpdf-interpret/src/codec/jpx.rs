//! JPEG 2000 decoding for `JPXDecode` image streams.
//!
//! The decoder reads raw codestreams (ISO/IEC 15444-1, Annex A) and images in the JP2
//! container (Annex I) and returns their components as interleaved 8-bit samples together
//! with the colour space and whether the last component is alpha. The PDF filter in
//! `syntax::filter::jpx` is its only user.
//!
//! - [`j2c`]: the codestream: header markers, tiles and packets, bitplane decoding with the
//!   arithmetic decoder, dequantisation, the inverse wavelet transform and the inverse
//!   multi-component transform.
//! - [`jp2`]: the JP2 boxes that describe the image: colour specification, palette,
//!   component mapping and channel definitions.
//! - [`math`]: the scalar floating-point helpers; [`reader`]: a byte and bit reader;
//!   [`error`]: why decoding failed.
//! - `tests`: differential tests against upstream on generated images and an optional corpus.
//!
//! The decoder is adapted from [`hayro-jpeg2000`](https://github.com/LaurenzV/hayro) 0.6.0
//! (MIT OR Apache-2.0, Copyright (c) The Hayro Authors) and produces the same samples as
//! upstream's scalar path. It is tailored to the PDF filter: no SIMD, no cancellation, no
//! `image` crate integration, and only the settings the filter uses. Parsing is always
//! lenient (upstream's `strict: false`) and palette indices are returned as they are
//! (upstream's `resolve_palette_indices: false`), because the PDF image dictionary supplies
//! the colour space of indexed images. Embedded ICC profiles are reported by their number of
//! channels only.
//!
//! Like upstream, the decoder converts some colour encodings itself, after the inverse
//! transforms: sYCC to RGB, YCCK to CMYK, and CIELab values to the normalised ranges of a Lab
//! ICC profile (reported as a three-channel ICC colour space).

mod error;
mod j2c;
mod jp2;
mod math;
mod reader;

#[cfg(test)]
mod tests;

use self::error::{ColorError, FormatError, Result, ValidationError, bail, err};
use self::j2c::Header;
use self::jp2::ImageBoxes;
use self::jp2::cdef::{ChannelAssociation, ChannelType};
use self::jp2::colr::{CieLab, EnumeratedColorspace};
use self::jp2::icc::ICCMetadata;
use self::math::{F32x8, LANES};

pub(crate) use self::j2c::{ComponentData, DecoderContext};

const JP2_MAGIC: &[u8] = b"\x00\x00\x00\x0C\x6A\x50\x20\x20";
const CODESTREAM_MAGIC: &[u8] = b"\xFF\x4F\xFF\x51";

/// A parsed JPEG 2000 image or codestream, ready to be decoded.
pub(crate) struct Image<'a> {
    codestream: &'a [u8],
    header: Header,
    boxes: ImageBoxes,
    has_alpha: bool,
    color_space: ColorSpace,
}

impl<'a> Image<'a> {
    /// Parse the headers of a JP2 file or a raw codestream.
    ///
    /// `target_resolution` is a hint: the decoder skips the highest resolution levels as long
    /// as the image stays at least that large.
    pub(crate) fn new(data: &'a [u8], target_resolution: Option<(u32, u32)>) -> Result<Self> {
        if data.starts_with(JP2_MAGIC) {
            jp2::parse(data, target_resolution)
        } else if data.starts_with(CODESTREAM_MAGIC) {
            j2c::parse(data, target_resolution)
        } else {
            err!(FormatError::InvalidSignature)
        }
    }

    /// Whether the last component of the decoded image is alpha.
    pub(crate) fn has_alpha(&self) -> bool {
        self.has_alpha
    }

    /// The colour space of the decoded image.
    pub(crate) fn color_space(&self) -> &ColorSpace {
        &self.color_space
    }

    /// The width of the decoded image, after skipping resolution levels.
    pub(crate) fn width(&self) -> u32 {
        self.header.size_data.image_width()
    }

    /// The height of the decoded image, after skipping resolution levels.
    pub(crate) fn height(&self) -> u32 {
        self.header.size_data.image_height()
    }

    /// The bit depth of the first component in the codestream.
    pub(crate) fn original_bit_depth(&self) -> u8 {
        // Assumes all components share the same precision.
        self.header.component_infos[0].size_info.precision
    }

    /// Decode the image into the buffers of `decoder_context`.
    pub(crate) fn decode<'b>(
        &'a self,
        decoder_context: &'b mut DecoderContext<'a>,
    ) -> Result<DecodedImage<'b>> {
        j2c::decode(self.codestream, &self.header, decoder_context)?;
        let decoded_components = &mut decoder_context.channel_data;

        if let Some(cdef) = &self.boxes.channel_definition {
            // Assumes each component is referenced only once.
            // TODO: Move the components instead of cloning them.
            let mut components = decoded_components
                .iter()
                .cloned()
                .zip(
                    cdef.channel_definitions
                        .iter()
                        .map(|c| match c.association {
                            ChannelAssociation::WholeImage => u16::MAX,
                            ChannelAssociation::Colour(c) => c,
                        }),
                )
                .collect::<Vec<_>>();
            components.sort_by_key(|c1| c1.1);
            *decoded_components = components.into_iter().map(|c| c.0).collect();
        }

        // Assumes all components share the same bit depth.
        let bit_depth = decoded_components[0].bit_depth;
        convert_color_space(decoded_components, &self.boxes, bit_depth)?;

        Ok(DecodedImage {
            components: decoded_components,
        })
    }
}

fn resolve_alpha_and_color_space(boxes: &ImageBoxes, header: &Header) -> Result<(ColorSpace, bool)> {
    let num_components = header.component_infos.len();

    let mut has_alpha = false;

    if let Some(cdef) = &boxes.channel_definition {
        let last = cdef.channel_definitions.last().unwrap();
        has_alpha = last.channel_type == ChannelType::Opacity;
    }

    let mut color_space = get_color_space(boxes, num_components)?;

    // Palette indices are returned unresolved, as a single gray component.
    if boxes.palette.is_some() {
        has_alpha = false;
        color_space = ColorSpace::Gray;
    }

    let actual_num_components = header.component_infos.len();

    if boxes.palette.is_none()
        && actual_num_components
            != (color_space.num_channels() + if has_alpha { 1 } else { 0 }) as usize
    {
        if actual_num_components == color_space.num_channels() as usize + 1 && !has_alpha {
            // Treat one extra component as alpha (OpenJPEG test orb-blue10-lin-j2k).
            has_alpha = true;
        } else if actual_num_components == 1 || (actual_num_components == 2 && has_alpha) {
            color_space = ColorSpace::Gray;
        } else if actual_num_components == 3 {
            color_space = ColorSpace::Rgb;
        } else if actual_num_components == 4 {
            if has_alpha {
                color_space = ColorSpace::Rgb;
            } else {
                color_space = ColorSpace::Cmyk;
            }
        } else {
            color_space = ColorSpace::Unknown {
                num_channels: u8::try_from(actual_num_components - usize::from(has_alpha))
                    .map_err(|_| ValidationError::TooManyChannels)?,
            };
        }
    }

    Ok((color_space, has_alpha))
}

/// The colour space of a decoded image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ColorSpace {
    /// A grayscale image.
    Gray,
    /// An RGB image.
    Rgb,
    /// A CMYK image.
    Cmyk,
    /// An unknown colour space.
    Unknown {
        /// The number of channels of the colour space.
        num_channels: u8,
    },
    /// An image with an ICC profile; RentnerPDF keeps only the profile's number of channels.
    Icc {
        /// The number of channels of the ICC profile.
        num_channels: u8,
    },
}

impl ColorSpace {
    /// The number of channels of the colour space, without alpha.
    pub(crate) fn num_channels(&self) -> u8 {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
            Self::Unknown { num_channels } | Self::Icc { num_channels } => *num_channels,
        }
    }
}

/// The decoded components of an image, in the order of the colour space with alpha last.
pub(crate) struct DecodedImage<'a> {
    components: &'a [ComponentData],
}

impl DecodedImage<'_> {
    /// The decoded components.
    #[cfg(test)]
    pub(crate) fn components(&self) -> &[ComponentData] {
        self.components
    }

    /// Return the decoded image as interleaved 8-bit samples.
    ///
    /// Every component is scaled from its own bit depth to 8 bits and rounded. Upstream
    /// splits this loop into SIMD blocks for up to four components of the same bit depth; the
    /// scalar form computes the same values.
    pub(crate) fn data_u8(&self) -> Vec<u8> {
        let components = self.components;
        let mut buf = vec![0; components[0].samples().len() * components.len()];

        let scales = components
            .iter()
            .map(|c| 255.0 / ((1_u32 << c.bit_depth) - 1) as f32)
            .collect::<Vec<_>>();

        for (sample, pixel) in buf.chunks_exact_mut(components.len()).enumerate() {
            for ((value, component), scale) in pixel.iter_mut().zip(components).zip(&scales) {
                *value = math::round_to_u8(component.container[sample] * scale);
            }
        }

        buf
    }
}

fn convert_color_space(
    components: &mut [ComponentData],
    boxes: &ImageBoxes,
    bit_depth: u8,
) -> Result<()> {
    if let Some(jp2::colr::ColorSpace::Enumerated(e)) = &boxes
        .color_specification
        .as_ref()
        .map(|i| &i.color_space)
    {
        match e {
            EnumeratedColorspace::Sycc => sycc_to_rgb(components, bit_depth)?,
            EnumeratedColorspace::CieLab(cielab) => cielab_to_rgb(components, bit_depth, cielab)?,
            EnumeratedColorspace::Ycck => ycck_to_cmyk(components, bit_depth)?,
            _ => {}
        }
    }

    Ok(())
}

fn get_color_space(boxes: &ImageBoxes, num_components: usize) -> Result<ColorSpace> {
    let cs = match boxes
        .color_specification
        .as_ref()
        .map(|c| &c.color_space)
        .unwrap_or(&jp2::colr::ColorSpace::Unknown)
    {
        jp2::colr::ColorSpace::Enumerated(e) => match e {
            EnumeratedColorspace::Cmyk | EnumeratedColorspace::Ycck => ColorSpace::Cmyk,
            EnumeratedColorspace::Srgb => ColorSpace::Rgb,
            // Upstream attaches a ProPhoto RGB profile here.
            EnumeratedColorspace::RommRgb => ColorSpace::Icc { num_channels: 3 },
            EnumeratedColorspace::EsRgb => ColorSpace::Rgb,
            EnumeratedColorspace::Greyscale => ColorSpace::Gray,
            EnumeratedColorspace::Sycc => ColorSpace::Rgb,
            // Upstream attaches a Lab profile here.
            EnumeratedColorspace::CieLab(_) => ColorSpace::Icc { num_channels: 3 },
            _ => bail!(FormatError::Unsupported),
        },
        jp2::colr::ColorSpace::Icc(icc) => {
            if let Some(metadata) = ICCMetadata::from_data(icc) {
                ColorSpace::Icc {
                    num_channels: metadata.color_space.num_components(),
                }
            } else {
                // Fall back to RGB for unparseable profiles (OpenJPEG test orb-blue10-lin-jp2).
                ColorSpace::Rgb
            }
        }
        jp2::colr::ColorSpace::Unknown => match num_components {
            1 => ColorSpace::Gray,
            3 => ColorSpace::Rgb,
            4 => ColorSpace::Cmyk,
            _ => ColorSpace::Unknown {
                num_channels: u8::try_from(num_components)
                    .map_err(|_| ValidationError::TooManyChannels)?,
            },
        },
    };

    Ok(cs)
}

#[inline(always)]
fn cielab_to_rgb(components: &mut [ComponentData], bit_depth: u8, lab: &CieLab) -> Result<()> {
    let (head, _) = components
        .split_at_mut_checked(3)
        .ok_or(ColorError::LabConversionFailed)?;

    let [l, a, b] = head else {
        unreachable!();
    };

    let prec0 = l.bit_depth;
    let prec1 = a.bit_depth;
    let prec2 = b.bit_depth;

    // Prevent underflows/divisions by zero further below.
    if prec0 < 4 || prec1 < 4 || prec2 < 4 {
        bail!(ColorError::LabConversionFailed);
    }

    let rl = lab.rl.unwrap_or(100);
    let ra = lab.ra.unwrap_or(170);
    let rb = lab.rb.unwrap_or(200);
    let ol = lab.ol.unwrap_or(0);
    let oa = lab.oa.unwrap_or(1 << (bit_depth - 1));
    let ob = lab
        .ob
        .unwrap_or((1 << (bit_depth - 2)) + (1 << (bit_depth - 3)));

    // Copied from OpenJPEG.
    let min_l = -(rl as f32 * ol as f32) / ((1 << prec0) - 1) as f32;
    let max_l = min_l + rl as f32;
    let min_a = -(ra as f32 * oa as f32) / ((1 << prec1) - 1) as f32;
    let max_a = min_a + ra as f32;
    let min_b = -(rb as f32 * ob as f32) / ((1 << prec2) - 1) as f32;
    let max_b = min_b + rb as f32;

    let bit_max = (1_u32 << bit_depth) - 1;

    let divisor_l = ((1 << prec0) - 1) as f32;
    let divisor_a = ((1 << prec1) - 1) as f32;
    let divisor_b = ((1 << prec2) - 1) as f32;

    let scale_l_final = bit_max as f32 / 100.0;
    let scale_ab_final = bit_max as f32 / 255.0;

    let l_offset = min_l * scale_l_final;
    let l_scale = (max_l - min_l) / divisor_l * scale_l_final;
    let a_offset = (min_a + 128.0) * scale_ab_final;
    let a_scale = (max_a - min_a) / divisor_a * scale_ab_final;
    let b_offset = (min_b + 128.0) * scale_ab_final;
    let b_scale = (max_b - min_b) / divisor_b * scale_ab_final;

    let l_offset_v = F32x8::splat(l_offset);
    let l_scale_v = F32x8::splat(l_scale);
    let a_offset_v = F32x8::splat(a_offset);
    let a_scale_v = F32x8::splat(a_scale);
    let b_offset_v = F32x8::splat(b_offset);
    let b_scale_v = F32x8::splat(b_scale);

    // Only normalizes the Lab values; upstream converts them through a Lab ICC profile.
    for ((l_chunk, a_chunk), b_chunk) in l
        .container
        .as_chunks_mut::<LANES>()
        .0
        .iter_mut()
        .zip(a.container.as_chunks_mut::<LANES>().0)
        .zip(b.container.as_chunks_mut::<LANES>().0)
    {
        let l_v = F32x8::from_slice(l_chunk);
        let a_v = F32x8::from_slice(a_chunk);
        let b_v = F32x8::from_slice(b_chunk);

        l_v.mul_add(l_scale_v, l_offset_v).store(l_chunk);
        a_v.mul_add(a_scale_v, a_offset_v).store(a_chunk);
        b_v.mul_add(b_scale_v, b_offset_v).store(b_chunk);
    }

    Ok(())
}

#[inline(always)]
fn ycck_to_cmyk(components: &mut [ComponentData], bit_depth: u8) -> Result<()> {
    sycc_to_rgb(components, bit_depth)?;

    let max_value = ((1_u32 << bit_depth) - 1) as f32;
    let max_v = F32x8::splat(max_value);

    for component in components.iter_mut().take(3) {
        let (chunks, remainder) = component.container.as_chunks_mut::<LANES>();
        for chunk in chunks {
            (max_v - F32x8::from_slice(chunk)).store(chunk);
        }
        for value in remainder {
            *value = max_value - *value;
        }
    }

    Ok(())
}

fn sycc_to_rgb(components: &mut [ComponentData], bit_depth: u8) -> Result<()> {
    let offset = (1_u32 << (bit_depth as u32 - 1)) as f32;
    let max_value = ((1_u32 << bit_depth as u32) - 1) as f32;

    let (head, _) = components
        .split_at_mut_checked(3)
        .ok_or(ColorError::SyccConversionFailed)?;

    let [y, cb, cr] = head else {
        unreachable!();
    };

    let offset_v = F32x8::splat(offset);
    let max_v = F32x8::splat(max_value);
    let zero_v = F32x8::splat(0.0);
    let cr_to_r = F32x8::splat(1.402);
    let cb_to_g = F32x8::splat(-0.344136);
    let cr_to_g = F32x8::splat(-0.714136);
    let cb_to_b = F32x8::splat(1.772);

    for ((y_chunk, cb_chunk), cr_chunk) in y
        .container
        .as_chunks_mut::<LANES>()
        .0
        .iter_mut()
        .zip(cb.container.as_chunks_mut::<LANES>().0)
        .zip(cr.container.as_chunks_mut::<LANES>().0)
    {
        let y_v = F32x8::from_slice(y_chunk);
        let cb_v = F32x8::from_slice(cb_chunk) - offset_v;
        let cr_v = F32x8::from_slice(cr_chunk) - offset_v;

        let r = cr_v.mul_add(cr_to_r, y_v);
        let g = cr_v.mul_add(cr_to_g, cb_v.mul_add(cb_to_g, y_v));
        let b = cb_v.mul_add(cb_to_b, y_v);

        r.min(max_v).max(zero_v).store(y_chunk);
        g.min(max_v).max(zero_v).store(cb_chunk);
        b.min(max_v).max(zero_v).store(cr_chunk);
    }

    Ok(())
}
