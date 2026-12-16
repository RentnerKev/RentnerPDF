//! Bitmap images: decoding PNG, JPEG, GIF and WebP files and writing them as image XObjects.
//!
//! The decoders and the container parsers live in the submodules. [`Image`] is cheap to hash
//! and clone and expensive to create, because the pixels are decoded (or the original data
//! is checked for direct use) when the image is created.
//!
//! JPEG data is embedded as is. A PNG without interlacing and without transparency
//! is embedded as its original zlib stream with the PNG predictors. Everything else is
//! decoded and compressed again, with the alpha channel as a soft mask.

#[allow(missing_docs)]
pub mod gif;
#[allow(missing_docs)]
pub mod jpeg;
#[allow(missing_docs)]
pub mod parser;
pub mod png;
#[cfg(feature = "viewer")]
mod viewer;
#[cfg(feature = "viewer")]
pub(crate) use viewer::ViewerPixels;
#[cfg(feature = "live-preview")]
mod web;
#[cfg(all(feature = "live-preview", feature = "viewer"))]
pub(crate) use web::png_file;
#[cfg(feature = "live-preview")]
pub(crate) use web::upright;
#[allow(missing_docs)]
pub mod webp;

use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::data::Data;
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::deflate::{ZlibEncoder, encode_zlib};
use crate::hash::SipHashable;
use crate::pdf::color::{MaybeDeviceColorSpace, cmyk_color_space, luma, rgb};
use crate::pdf::configure::ValidationError;
use crate::pdf::error::Error;
use crate::pdf::icc::{GenericIccProfile, IccProfile};
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::writer::{Dict, Finish, Name, Ref, Str};

pub use parser::RasterHeaderError;

/// The number of bits per colour component.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone)]
pub enum BitsPerComponent {
    /// Eight bits per component.
    Eight,
    /// Sixteen bits per component.
    Sixteen,
}

impl BitsPerComponent {
    fn as_u8(self) -> u8 {
        match self {
            Self::Eight => 8,
            Self::Sixteen => 16,
        }
    }
}

/// The colour space of an image.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone)]
pub enum ImageColorspace {
    /// Red, green and blue.
    Rgb,
    /// Grey.
    Luma,
    /// Cyan, magenta, yellow and black.
    Cmyk,
}

impl ImageColorspace {
    /// The number of colour components.
    pub fn num_components(self) -> u8 {
        match self {
            Self::Rgb => 3,
            Self::Luma => 1,
            Self::Cmyk => 4,
        }
    }
}

fn matches_icc_profile(space: ImageColorspace, profile: &GenericIccProfile) -> bool {
    matches!(
        (space, profile),
        (ImageColorspace::Rgb, GenericIccProfile::Rgb(_))
            | (ImageColorspace::Luma, GenericIccProfile::Luma(_))
            | (ImageColorspace::Cmyk, GenericIccProfile::Cmyk(_))
    )
}

/// The layout of decoded samples.
#[derive(Clone, Copy)]
enum SampleSpace {
    Rgb,
    Rgba,
    Luma,
    LumaAlpha,
}

struct SampledRepr {
    /// The zlib-compressed colour samples.
    color_channel: Vec<u8>,
    /// The zlib-compressed alpha samples, if any pixel is not opaque.
    alpha_channel: Option<Vec<u8>>,
    bits_per_component: BitsPerComponent,
}

struct JpegRepr {
    data: Data,
    invert_cmyk: bool,
    disable_color_transform: bool,
}

struct PngRepr {
    data: Vec<u8>,
    bit_depth: u8,
    color_type: png::Color,
    palette: Option<Vec<u8>>,
}

enum Repr {
    Sampled(SampledRepr),
    Jpeg(JpegRepr),
    Png(PngRepr),
}

impl Repr {
    fn bits_per_component(&self) -> u8 {
        match self {
            Self::Sampled(s) => s.bits_per_component.as_u8(),
            Self::Jpeg(_) => 8,
            Self::Png(p) => p.bit_depth,
        }
    }
}

/// How the image's binary streams are written to the PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageEmbedding {
    /// The original JPEG file is used as the DCT stream.
    Jpeg,
    /// The original PNG IDAT bytes are used as the Flate stream.
    Png,
    /// Decoded samples are written as new Flate streams.
    Flate,
}

/// An image format of your own, for pixels that come from somewhere else.
///
/// An implementor should be cheap to hash and clone.
pub trait CustomImage: Hash + Clone + Send + Sync + 'static {
    /// The raw bytes of the colour channel.
    fn color_channel(&self) -> &[u8];
    /// The raw bytes of the alpha channel, if any.
    fn alpha_channel(&self) -> Option<&[u8]>;
    /// The bits per component.
    fn bits_per_component(&self) -> BitsPerComponent;
    /// The dimensions.
    fn size(&self) -> (u32, u32);
    /// The ICC profile, if any.
    fn icc_profile(&self) -> Option<&[u8]>;
    /// The colour space.
    fn color_space(&self) -> ImageColorspace;
}

struct ImageMetadata {
    size: (u32, u32),
    color_space: ImageColorspace,
    has_alpha: bool,
    bits_per_component: BitsPerComponent,
    icc: Option<GenericIccProfile>,
}

struct ImageRepr {
    inner: Result<Repr, String>,
    metadata: ImageMetadata,
    sip: u128,
    interpolate: bool,
}

impl Debug for ImageRepr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ImageRepr {..}")
    }
}

impl Hash for ImageRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.sip.hash(state);
        self.interpolate.hash(state);
    }
}

impl PartialEq for ImageRepr {
    fn eq(&self, other: &Self) -> bool {
        self.sip == other.sip && self.interpolate == other.interpolate
    }
}

impl Eq for ImageRepr {}

/// A bitmap image. Cheap to hash and clone, expensive to create.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct Image(Arc<ImageRepr>);

impl Image {
    fn new(
        inner: Result<Repr, String>,
        metadata: ImageMetadata,
        sip: u128,
        interpolate: bool,
    ) -> Self {
        Self(Arc::new(ImageRepr {
            inner,
            metadata,
            sip,
            interpolate,
        }))
    }

    /// The embedding method and the encoded bytes in the binary image and mask streams, or
    /// `None` if the pixels could not be decoded.
    pub fn embedding(&self) -> Option<(ImageEmbedding, usize)> {
        Some(match self.0.inner.as_ref().ok()? {
            Repr::Jpeg(jpeg) => (ImageEmbedding::Jpeg, jpeg.data.as_ref().len()),
            Repr::Png(png) => (ImageEmbedding::Png, png.data.len()),
            Repr::Sampled(samples) => (
                ImageEmbedding::Flate,
                samples.color_channel.len() + samples.alpha_channel.as_ref().map_or(0, Vec::len),
            ),
        })
    }

    /// Reads a PNG file. If possible the original zlib stream is embedded; otherwise the
    /// image is decoded and compressed again.
    pub fn from_png(data: Data, interpolate: bool) -> Result<Self, String> {
        Self::read_png(data, interpolate, false)
    }

    /// Reads a PNG file and fails if it cannot be embedded without decoding.
    pub fn from_png_native(data: Data, interpolate: bool) -> Result<Self, String> {
        Self::read_png(data, interpolate, true)
    }

    fn read_png(data: Data, interpolate: bool, direct: bool) -> Result<Self, String> {
        let png = png::Png::read(data.as_ref()).map_err(|error| error.to_string())?;
        if direct && !png.can_embed() {
            return Err("PNG cannot be embedded without decoding".into());
        }
        let header = png.header;
        let color_space = header.color.color_space();
        let bits_per_component = if header.depth == 16 {
            BitsPerComponent::Sixteen
        } else {
            BitsPerComponent::Eight
        };
        let metadata = ImageMetadata {
            size: header.size,
            color_space,
            has_alpha: header.color.has_alpha() || png.transparency.is_some(),
            bits_per_component,
            icc: png
                .icc_profile
                .as_deref()
                .and_then(|profile| icc_profile_of(profile, color_space)),
        };
        let sip = data.as_ref().sip_hash();
        let inner = if png.can_embed() {
            let palette = png.palette.filter(|_| header.color == png::Color::Indexed);
            Ok(Repr::Png(PngRepr {
                data: png.idat,
                bit_depth: header.depth,
                color_type: header.color,
                palette,
            }))
        } else {
            png.decode()
                .map(|decoded| {
                    let space = match (header.color, png.transparency.is_some()) {
                        (png::Color::Luma, false) => SampleSpace::Luma,
                        (png::Color::LumaAlpha, _) | (png::Color::Luma, true) => {
                            SampleSpace::LumaAlpha
                        }
                        (png::Color::Rgb | png::Color::Indexed, false) => SampleSpace::Rgb,
                        (png::Color::Rgba, _) | (png::Color::Rgb | png::Color::Indexed, true) => {
                            SampleSpace::Rgba
                        }
                    };
                    sampled(&decoded, space, bits_per_component)
                })
                .map_err(|error| error.to_string())
        };
        Ok(Self::new(inner, metadata, sip, interpolate))
    }

    /// Reads a JPEG file; its data is embedded as is.
    pub fn from_jpeg(data: Data, interpolate: bool) -> Result<Self, String> {
        Self::read_jpeg(data, interpolate, |jpeg| {
            jpeg.icc
                .as_deref()
                .and_then(|profile| icc_profile_of(profile, jpeg.color_space))
        })
    }

    fn read_jpeg(
        data: Data,
        interpolate: bool,
        icc_profile: impl FnOnce(&jpeg::Jpeg) -> Option<GenericIccProfile>,
    ) -> Result<Self, String> {
        let jpeg = jpeg::Jpeg::read(data.as_ref()).map_err(|error| error.to_string())?;
        let metadata = ImageMetadata {
            size: jpeg.size,
            color_space: jpeg.color_space,
            has_alpha: false,
            bits_per_component: BitsPerComponent::Eight,
            icc: icc_profile(&jpeg),
        };
        let sip = data.as_ref().sip_hash();
        let repr = Repr::Jpeg(JpegRepr {
            invert_cmyk: jpeg.invert_cmyk,
            disable_color_transform: jpeg.disable_color_transform,
            data,
        });
        Ok(Self::new(Ok(repr), metadata, sip, interpolate))
    }

    /// Reads the first frame of a GIF file.
    pub fn from_gif(data: Data, interpolate: bool) -> Result<Self, String> {
        let metadata = ImageMetadata {
            size: gif::canvas(data.as_ref()).map_err(|error| error.to_string())?,
            color_space: ImageColorspace::Rgb,
            has_alpha: true,
            bits_per_component: BitsPerComponent::Eight,
            icc: None,
        };
        let inner = gif::decode(data.as_ref())
            .map(|pixels| sampled(&pixels, SampleSpace::Rgba, BitsPerComponent::Eight))
            .map_err(|error| error.to_string());
        Ok(Self::new(
            inner,
            metadata,
            data.as_ref().sip_hash(),
            interpolate,
        ))
    }

    /// Reads a WebP file. Animated images use the first frame.
    pub fn from_webp(data: Data, interpolate: bool) -> Result<Self, String> {
        let image = webp::WebP::read(data.as_ref()).map_err(|error| error.to_string())?;
        let color_space = ImageColorspace::Rgb;
        let metadata = ImageMetadata {
            size: image.size(),
            has_alpha: image.alpha,
            bits_per_component: BitsPerComponent::Eight,
            color_space,
            icc: image
                .icc
                .and_then(|profile| icc_profile_of(profile, color_space)),
        };
        let space = if image.alpha {
            SampleSpace::Rgba
        } else {
            SampleSpace::Rgb
        };
        let inner = image
            .decode()
            .map(|pixels| sampled(&pixels, space, BitsPerComponent::Eight))
            .map_err(|error| error.to_string());
        Ok(Self::new(
            inner,
            metadata,
            data.as_ref().sip_hash(),
            interpolate,
        ))
    }

    /// Wraps pixels from a custom source. The channel lengths must match the size, the
    /// colour space and the bits per component.
    pub fn from_custom<T: CustomImage>(image: T, interpolate: bool) -> Result<Self, String> {
        let sip = (image.clone(), interpolate).sip_hash();
        let size = image.size();
        let bits_per_component = image.bits_per_component();
        let color_space = image.color_space();
        let bytes_per_component = usize::from(bits_per_component.as_u8() / 8);
        let pixels = (size.0 as usize)
            .checked_mul(size.1 as usize)
            .and_then(|pixels| pixels.checked_mul(bytes_per_component))
            .ok_or("the image is too large")?;
        if image.color_channel().len() != pixels * usize::from(color_space.num_components()) {
            return Err("the color channel does not match the image size".into());
        }
        if image
            .alpha_channel()
            .is_some_and(|alpha| alpha.len() != pixels)
        {
            return Err("the alpha channel does not match the image size".into());
        }
        let metadata = ImageMetadata {
            size,
            color_space,
            has_alpha: image.alpha_channel().is_some(),
            bits_per_component,
            icc: image
                .icc_profile()
                .and_then(|profile| icc_profile_of(profile, color_space)),
        };
        #[cfg(rentnerpdf_layout_viewer)]
        let repr = Repr::Sampled(SampledRepr {
            color_channel: image.color_channel().to_vec(),
            alpha_channel: image.alpha_channel().map(<[u8]>::to_vec),
            bits_per_component,
        });
        #[cfg(not(rentnerpdf_layout_viewer))]
        let repr = Repr::Sampled(SampledRepr {
            color_channel: encode_zlib(image.color_channel()),
            alpha_channel: image.alpha_channel().map(encode_zlib),
            bits_per_component,
        });
        Ok(Self::new(Ok(repr), metadata, sip, interpolate))
    }

    /// An RGB image from RGBA bytes, eight bits per channel.
    pub fn from_rgba8(data: Vec<u8>, width: u32, height: u32) -> Self {
        let sip = data.sip_hash();
        let metadata = ImageMetadata {
            has_alpha: true,
            size: (width, height),
            bits_per_component: BitsPerComponent::Eight,
            color_space: ImageColorspace::Rgb,
            icc: None,
        };
        let repr = sampled(&data, SampleSpace::Rgba, BitsPerComponent::Eight);
        Self::new(Ok(repr), metadata, sip, false)
    }

    /// The width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.0.metadata.size
    }
}

impl Cacheable for Image {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let location = ser.location;
        let soft_mask_id = self.0.metadata.has_alpha.then(|| {
            ser.register_validation_error(ValidationError::Transparency(location));
            ser.new_ref()
        });
        let color_space = self.0.metadata.color_space;
        let icc_ref = self.0.metadata.icc.clone().and_then(|profile| {
            // A version that cannot read the profile gets the plain colour space.
            (ser.settings.pdf_version().supports_icc(profile.metadata())
                && matches_icc_profile(color_space, &profile))
            .then(|| profile.register_color_space(ser))
        });
        if self.0.interpolate {
            ser.register_validation_error(ValidationError::ImageInterpolation(location));
        }
        let base = match color_space {
            ImageColorspace::Rgb => rgb::color_space(ser.settings.no_device_cs),
            ImageColorspace::Luma => luma::color_space(ser.settings.no_device_cs),
            ImageColorspace::Cmyk => cmyk_color_space(ser),
        };
        let base = ser.register_color_space(base);

        if !ser
            .settings
            .pdf_version()
            .supports_bit_depth(self.0.metadata.bits_per_component)
        {
            ser.image_errors
                .push(Error::SixteenBitImage(self, location));
            return;
        }
        let repr = match &self.0.inner {
            Ok(repr) => repr,
            Err(message) => {
                let error = Error::Image(self.clone(), location, message.clone());
                ser.image_errors.push(error);
                return;
            }
        };

        let (width, height) = self.0.metadata.size;
        let filter = match repr {
            Repr::Sampled(s) => ser.filter_stream_deflated(&s.color_channel),
            Repr::Jpeg(j) => ser.filter_stream_jpeg(j.data.as_ref(), j.disable_color_transform),
            Repr::Png(p) => ser.filter_stream_png(
                &p.data,
                p.color_type.samples() as i32,
                i32::from(p.bit_depth),
                width as i32,
            ),
        };
        let mask_filter = match repr {
            Repr::Sampled(s) => s
                .alpha_channel
                .as_ref()
                .map(|data| ser.filter_stream_deflated(data)),
            Repr::Jpeg(_) | Repr::Png(_) => None,
        };
        let bits = i32::from(repr.bits_per_component());

        let mut chunk = ser.new_chunk();
        let alpha_mask = mask_filter.zip(soft_mask_id).map(|(mask, id)| {
            let mut s_mask = chunk.image_xobject(id, mask.data());
            mask.write_filters(&mut s_mask);
            s_mask.width(width as i32);
            s_mask.height(height as i32);
            // The colour space of a soft mask must be DeviceGray.
            s_mask.pair(Name(b"ColorSpace"), Name(b"DeviceGray"));
            if self.0.interpolate {
                s_mask.interpolate(true);
            }
            s_mask.bits_per_component(bits);
            id
        });

        let mut image = chunk.image_xobject(root, filter.data());
        filter.write_filters(&mut image);
        image.width(width as i32);
        image.height(height as i32);
        if let Repr::Png(PngRepr {
            color_type: png::Color::Indexed,
            palette: Some(palette),
            ..
        }) = repr
        {
            write_indexed(icc_ref, base, palette, &mut image);
        } else if let Some(icc_ref) = icc_ref {
            image.pair(Name(b"ColorSpace"), icc_ref);
        } else {
            base.write(image.insert(Name(b"ColorSpace")));
        }
        if self.0.interpolate {
            image.interpolate(true);
        }
        // Photoshop writes CMYK JPEGs inverted.
        if let Repr::Jpeg(j) = repr
            && j.invert_cmyk
        {
            image.decode([1.0, 0.0].repeat(usize::from(color_space.num_components())));
        }
        image.bits_per_component(bits);
        if let Some(mask) = alpha_mask {
            image.s_mask(mask);
        }
        image.finish();
        ser.chunk(Section::Images).extend(&chunk);
    }
}

impl Serializer {
    /// Registers an image and returns its reference.
    pub(crate) fn register_image(&mut self, image: Image) -> Ref {
        self.register(image)
    }
}

fn write_indexed(
    icc_ref: Option<Ref>,
    base: MaybeDeviceColorSpace,
    palette: &[u8],
    target: &mut Dict<'_>,
) {
    let mut space = target.insert(Name(b"ColorSpace")).array();
    space.item(Name(b"Indexed"));
    match icc_ref {
        Some(reference) => {
            space.item(reference);
        }
        None => base.write(space.push()),
    }
    space.item((palette.len() / 3 - 1) as i32);
    space.item(Str(palette));
    space.finish();
}

fn icc_profile_of(data: &[u8], color_space: ImageColorspace) -> Option<GenericIccProfile> {
    Some(match color_space {
        ImageColorspace::Rgb => GenericIccProfile::Rgb(IccProfile::new(data)?),
        ImageColorspace::Luma => GenericIccProfile::Luma(IccProfile::new(data)?),
        ImageColorspace::Cmyk => GenericIccProfile::Cmyk(IccProfile::new(data)?),
    })
}

/// Compresses decoded samples, splitting off the alpha channel when a pixel is not opaque.
/// In the layout-preview WASM build, samples stay uncompressed so the viewer skips a
/// deflate/inflate round trip and does not link the zlib encoder.
#[cfg(not(rentnerpdf_layout_viewer))]
fn sampled(data: &[u8], space: SampleSpace, bits_per_component: BitsPerComponent) -> Repr {
    let (color_channel, alpha_channel) = match (space, bits_per_component) {
        (SampleSpace::Rgb | SampleSpace::Luma, _) => (encode_zlib(data), None),
        (SampleSpace::Rgba, BitsPerComponent::Eight) => split_channels::<3, 1>(data),
        (SampleSpace::Rgba, BitsPerComponent::Sixteen) => split_channels::<6, 2>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Eight) => split_channels::<1, 1>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Sixteen) => split_channels::<2, 2>(data),
    };
    Repr::Sampled(SampledRepr {
        color_channel,
        alpha_channel,
        bits_per_component,
    })
}

#[cfg(rentnerpdf_layout_viewer)]
fn sampled(data: &[u8], space: SampleSpace, bits_per_component: BitsPerComponent) -> Repr {
    let (color_channel, alpha_channel) = match (space, bits_per_component) {
        (SampleSpace::Rgb | SampleSpace::Luma, _) => (data.to_vec(), None),
        (SampleSpace::Rgba, BitsPerComponent::Eight) => split_raw_channels::<3, 1>(data),
        (SampleSpace::Rgba, BitsPerComponent::Sixteen) => split_raw_channels::<6, 2>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Eight) => split_raw_channels::<1, 1>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Sixteen) => split_raw_channels::<2, 2>(data),
    };
    Repr::Sampled(SampledRepr {
        color_channel,
        alpha_channel,
        bits_per_component,
    })
}

#[cfg(rentnerpdf_layout_viewer)]
fn split_raw_channels<const C: usize, const A: usize>(data: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    let pixel = C + A;
    let count = data.len() / pixel;
    let translucent = data
        .chunks_exact(pixel)
        .any(|px| px[C..].iter().any(|&byte| byte != 255));
    let mut colors = Vec::with_capacity(count * C);
    let mut alphas = translucent.then(|| Vec::with_capacity(count * A));
    for px in data.chunks_exact(pixel) {
        colors.extend_from_slice(&px[..C]);
        if let Some(alphas) = &mut alphas {
            alphas.extend_from_slice(&px[C..]);
        }
    }
    (colors, alphas)
}

/// One zlib stream under construction and the bytes waiting for it.
#[cfg(not(rentnerpdf_layout_viewer))]
struct ChannelEncoder {
    encoder: ZlibEncoder,
    buffer: Vec<u8>,
}

#[cfg(not(rentnerpdf_layout_viewer))]
impl ChannelEncoder {
    fn new(capacity: usize) -> Self {
        Self {
            encoder: ZlibEncoder::new(),
            buffer: Vec::with_capacity(capacity),
        }
    }

    fn flush(&mut self) {
        self.encoder.write(&self.buffer);
        self.buffer.clear();
    }
}

/// Separates interleaved pixels of `C` colour bytes and `A` alpha bytes into two zlib
/// streams. There is no alpha stream when every alpha byte is 255.
#[cfg(not(rentnerpdf_layout_viewer))]
fn split_channels<const C: usize, const A: usize>(data: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    const BATCH_BYTES: usize = 16 * 1024;
    let pixel = C + A;
    let translucent = data
        .chunks_exact(pixel)
        .any(|pixel| pixel[C..].iter().any(|&byte| byte != 255));
    // Batches hold whole pixels so that both channels advance together.
    let batch_bytes = BATCH_BYTES / pixel * pixel;

    let mut colors = ChannelEncoder::new(batch_bytes / pixel * C);
    let mut alphas = translucent.then(|| ChannelEncoder::new(batch_bytes / pixel * A));
    for batch in data.chunks(batch_bytes) {
        colors.buffer.clear();
        if let Some(alphas) = &mut alphas {
            alphas.buffer.clear();
        }
        for px in batch.chunks_exact(pixel) {
            colors.buffer.extend_from_slice(&px[..C]);
            if let Some(alphas) = &mut alphas {
                alphas.buffer.extend_from_slice(&px[C..]);
            }
        }
        colors.flush();
        if let Some(alphas) = &mut alphas {
            alphas.flush();
        }
    }
    (
        colors.encoder.finish(),
        alphas.map(|alphas| alphas.encoder.finish()),
    )
}

#[cfg(test)]
mod tests;
