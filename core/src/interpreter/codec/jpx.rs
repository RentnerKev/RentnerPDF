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
//!
//! Deliberate deviations from upstream, which the differential tests account for:
//!
//! - Resources are bounded: a memory budget for everything sized by header fields, at most
//!   65535 tiles, and no more magnitude bitplanes than a coefficient can hold
//!   ([`error::LimitError`]).
//! - Malformed headers that upstream misreads fail or are ignored instead: QCD/QCC markers
//!   of the wrong length, truncated CRG markers, empty images and channel definitions that
//!   do not describe every component once.
//! - Tile-part headers override all coding parameters of their tile, as A.6 requires, and
//!   the multi-component transform follows the parameters of each tile.
//! - Opacity channels go last whatever their association; colour components of a precision
//!   other than the first are converted at their own precision; `colr` boxes of method 3
//!   (any ICC profile, ISO/IEC 15444-2) are read like method 2.
//! - Images with a palette must have a single component, the palette index.

mod error;
mod j2c;
mod jp2;
mod math;
mod reader;

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
pub(crate) mod test_codestream;
#[cfg(test)]
mod tests;

use self::error::{ColorError, FormatError, Result, ValidationError, bail, err};
use self::j2c::Header;
use self::jp2::ImageBoxes;
use self::jp2::cdef::ChannelType;
use self::jp2::colr::{CieLab, EnumeratedColorspace};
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
            j2c::parse(data, target_resolution, None)
        } else {
            err!(FormatError::InvalidSignature)
        }
    }

    /// Parse the main header of a raw codestream whose colour space has the given number of
    /// channels, as a PDF image dictionary specifies it. One more component is alpha.
    ///
    /// Like upstream's `Image::from_codestream`, except that three components with
    /// subsampled chroma are still converted from sYCC, as [`Image::new`] does.
    pub(crate) fn from_codestream(
        data: &'a [u8],
        color_channels: u8,
        target_resolution: Option<(u32, u32)>,
    ) -> Result<Self> {
        if data.starts_with(CODESTREAM_MAGIC) {
            j2c::parse(data, target_resolution, Some(color_channels))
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

    /// The number of components in the codestream.
    pub(crate) fn num_components(&self) -> usize {
        self.header.component_infos.len()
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
        // Assumes all components share the same precision. A codestream has at least one
        // component.
        self.header
            .component_infos
            .first()
            .map_or(0, |info| info.size_info.precision)
    }

    /// Decode the image into the buffers of `decoder_context`.
    pub(crate) fn decode<'b>(
        &'a self,
        decoder_context: &'b mut DecoderContext<'a>,
    ) -> Result<DecodedImage<'b>> {
        j2c::decode(self.codestream, &self.header, decoder_context)?;
        let decoded_components = &mut decoder_context.channel_data;

        if let Some(cdef) = &self.boxes.channel_definition {
            // The channel definitions cover each component once, which
            // `resolve_alpha_and_color_space` checked.
            let mut components = std::mem::take(decoded_components)
                .into_iter()
                .zip(cdef.channel_definitions.iter().map(|c| c.order()))
                .collect::<Vec<_>>();
            components.sort_by_key(|c1| c1.1);
            *decoded_components = components.into_iter().map(|c| c.0).collect();
        }

        convert_color_space(decoded_components, &self.boxes)?;

        Ok(DecodedImage {
            components: decoded_components,
        })
    }
}

/// Derive the colour space of the decoded image and whether its last component is alpha.
///
/// Drops channel definitions that do not describe each component once (I.5.3.6 requires a
/// complete list); upstream applies them partially, which can drop or misplace components.
fn resolve_alpha_and_color_space(
    boxes: &mut ImageBoxes,
    header: &Header,
) -> Result<(ColorSpace, bool)> {
    let num_components = header.component_infos.len();

    boxes.channel_definition = boxes
        .channel_definition
        .take()
        .filter(|cdef| cdef.channel_definitions.len() == num_components);

    let mut has_alpha = false;

    if let Some(cdef) = &boxes.channel_definition {
        // The channel that the reordering in `Image::decode` puts last. Upstream checks the
        // last channel in codestream order, which misses opacity that is not last there.
        has_alpha = cdef
            .channel_definitions
            .iter()
            .max_by_key(|c| c.order())
            .is_some_and(|last| last.channel_type == ChannelType::Opacity);
    }

    let mut color_space = get_color_space(boxes, num_components)?;

    // Palette indices are returned unresolved, as a single gray component.
    if boxes.palette.is_some() {
        // Further components, such as alpha next to the index, would be interleaved with the
        // index; upstream returns them as a gray image of the wrong size.
        if num_components != 1 {
            bail!(FormatError::Unsupported);
        }

        has_alpha = false;
        color_space = ColorSpace::Gray;
    }

    let actual_num_components = header.component_infos.len();
    // In `usize`: the channels of an unknown colour space and alpha can exceed `u8`.
    let num_channels = usize::from(color_space.num_channels());

    if boxes.palette.is_none() && actual_num_components != num_channels + usize::from(has_alpha) {
        if actual_num_components == num_channels + 1 && !has_alpha {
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

    /// Return all components as interleaved 8-bit samples, like upstream's `data_u8`.
    #[cfg(test)]
    pub(crate) fn data_u8(&self) -> Option<Vec<u8>> {
        interleave_u8(self.components)
    }

    /// Return the colour components as interleaved 8-bit samples and, if the image has
    /// alpha, the last component separately.
    ///
    /// Every component is scaled from its own bit depth to 8 bits and rounded, as in
    /// upstream's `data_u8`; alpha is taken from its component instead of being split off the
    /// interleaved samples. `None` if the components differ in size.
    pub(crate) fn color_and_alpha_u8(&self, has_alpha: bool) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        let (color, alpha) = if has_alpha {
            let (alpha, color) = self.components.split_last()?;

            (color, Some(alpha))
        } else {
            (self.components, None)
        };

        let alpha = match alpha {
            Some(alpha) => Some(interleave_u8(std::slice::from_ref(alpha))?),
            None => None,
        };

        Some((interleave_u8(color)?, alpha))
    }
}

/// Interleave the components as 8-bit samples.
///
/// Upstream splits this loop into SIMD blocks for up to four components of the same bit
/// depth; the scalar form computes the same values.
fn interleave_u8(components: &[ComponentData]) -> Option<Vec<u8>> {
    let sample_count = components.first()?.samples().len();
    if components
        .iter()
        .any(|component| component.samples().len() != sample_count)
    {
        return None;
    }

    let mut buf = vec![0; sample_count.checked_mul(components.len())?];

    for (channel, component) in components.iter().enumerate() {
        let outputs = buf[channel..].iter_mut().step_by(components.len());
        let samples = component.samples();

        if component.bit_depth == 8 {
            // The scale is exactly 1.0, so the multiplication can be skipped.
            for (value, sample) in outputs.zip(samples) {
                *value = math::round_to_u8(*sample);
            }
        } else {
            let scale = 255.0 / ((1_u64 << component.bit_depth) - 1) as f32;

            for (value, sample) in outputs.zip(samples) {
                *value = math::round_to_u8(sample * scale);
            }
        }
    }

    Some(buf)
}

fn convert_color_space(components: &mut [ComponentData], boxes: &ImageBoxes) -> Result<()> {
    if let Some(jp2::colr::ColorSpace::Enumerated(e)) =
        &boxes.color_specification.as_ref().map(|i| &i.color_space)
    {
        match e {
            EnumeratedColorspace::Sycc => sycc_to_rgb(components)?,
            EnumeratedColorspace::CieLab(cielab) => cielab_to_rgb(components, cielab)?,
            EnumeratedColorspace::Ycck => ycck_to_cmyk(components)?,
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
        jp2::colr::ColorSpace::Icc { num_channels } => match num_channels {
            Some(num_channels) => ColorSpace::Icc {
                num_channels: *num_channels,
            },
            // Fall back to RGB for unparseable profiles (OpenJPEG test orb-blue10-lin-jp2).
            None => ColorSpace::Rgb,
        },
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

/// `2^bits - 1` as a float, without the overflow of a 32-bit shift.
fn max_sample(bits: u8) -> f32 {
    ((1_u64 << bits.min(63)) - 1) as f32
}

/// Bring chroma samples to the precision of luma, keeping them centred.
///
/// Upstream applies the offsets and limits of the first component to all three, so chroma of
/// another precision is decoded wrongly there.
fn match_chroma_precision(chroma: &mut ComponentData, bit_depth: u8) {
    if chroma.bit_depth == bit_depth {
        return;
    }

    let from = (1_u64 << chroma.bit_depth.saturating_sub(1)) as f32;
    let to = (1_u64 << bit_depth.saturating_sub(1)) as f32;
    let factor = math::pow2i(i32::from(bit_depth) - i32::from(chroma.bit_depth));

    for sample in chroma.container.iter_mut() {
        *sample = (*sample - from) * factor + to;
    }

    chroma.bit_depth = bit_depth;
}

#[inline(always)]
fn cielab_to_rgb(components: &mut [ComponentData], lab: &CieLab) -> Result<()> {
    let [l, a, b, ..] = components else {
        bail!(ColorError::LabConversionFailed);
    };

    let prec0 = l.bit_depth;
    let prec1 = a.bit_depth;
    let prec2 = b.bit_depth;
    let bit_depth = prec0;

    // Prevent underflows/divisions by zero further below.
    if prec0 < 4 || prec1 < 4 || prec2 < 4 {
        bail!(ColorError::LabConversionFailed);
    }

    let rl = lab.rl.unwrap_or(100);
    let ra = lab.ra.unwrap_or(170);
    let rb = lab.rb.unwrap_or(200);
    let ol = lab.ol.unwrap_or(0);
    // The default offsets follow the precision of their own component (M.11.7.4.1);
    // upstream takes the precision of L.
    let oa = lab.oa.unwrap_or(1 << (prec1 - 1));
    let ob = lab.ob.unwrap_or((1 << (prec2 - 2)) + (1 << (prec2 - 3)));

    // Copied from OpenJPEG (see THIRD_PARTY_NOTICES.md). The divisors are computed in
    // 64 bits, where upstream's 32-bit shift overflows for a precision of 31 (with the
    // same float in release builds).
    let divisor_l = max_sample(prec0);
    let divisor_a = max_sample(prec1);
    let divisor_b = max_sample(prec2);

    let min_l = -(rl as f32 * ol as f32) / divisor_l;
    let max_l = min_l + rl as f32;
    let min_a = -(ra as f32 * oa as f32) / divisor_a;
    let max_a = min_a + ra as f32;
    let min_b = -(rb as f32 * ob as f32) / divisor_b;
    let max_b = min_b + rb as f32;

    let bit_max = max_sample(bit_depth);

    let scale_l_final = bit_max / 100.0;
    let scale_ab_final = bit_max / 255.0;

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

    // All three are now in the range of L.
    a.bit_depth = bit_depth;
    b.bit_depth = bit_depth;

    Ok(())
}

#[inline(always)]
fn ycck_to_cmyk(components: &mut [ComponentData]) -> Result<()> {
    sycc_to_rgb(components)?;

    let Some(first) = components.first() else {
        bail!(ColorError::SyccConversionFailed);
    };
    let max_value = max_sample(first.bit_depth);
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

fn sycc_to_rgb(components: &mut [ComponentData]) -> Result<()> {
    let [y, cb, cr, ..] = components else {
        bail!(ColorError::SyccConversionFailed);
    };

    let bit_depth = y.bit_depth;
    match_chroma_precision(cb, bit_depth);
    match_chroma_precision(cr, bit_depth);

    let offset = (1_u64 << bit_depth.saturating_sub(1)) as f32;
    let max_value = max_sample(bit_depth);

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
