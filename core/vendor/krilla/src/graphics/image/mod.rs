//! Creating and using bitmap images.
//!
//! krilla allows you to add bitmap images to your PDF very easily.
//! The currently supported formats include
//! - PNG
//! - JPG
//! - GIF
//! - WEBP
//! - Custom image formats via [`CustomImage`]

mod gif;
mod jpeg;
mod parser;
mod png;

pub use gif::gif_first_frame_dimensions;
pub use jpeg::jpeg_dimensions;
pub use parser::RasterHeaderError;

use std::fmt::{Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::ops::DerefMut;
use std::sync::Arc;

use pdf_writer::{Dict, Finish, Name, Ref, Str};

use crate::chunk_container::ChunkContainer;
use crate::configure::ValidationError;
use crate::error::KrillaError;
use crate::graphics::color::DEVICE_GRAY;
use crate::graphics::color::{cmyk, luma, rgb};
use crate::graphics::icc::{GenericICCProfile, ICCBasedColorSpace, ICCProfile};
use crate::serialize::{MaybeDeviceColorSpace, SerializeContext};
use crate::stream::{deflate_encode, FilterStreamBuilder};
use crate::util::{Deferred, NameExt, SipHashable};
use crate::Data;

/// The number of bits per color component.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone)]
pub enum BitsPerComponent {
    /// Eight bits per component.
    Eight,
    /// Sixteen bits per component.
    Sixteen,
}

impl BitsPerComponent {
    fn as_u8(&self) -> u8 {
        match self {
            BitsPerComponent::Eight => 8,
            BitsPerComponent::Sixteen => 16,
        }
    }
}

/// The color space of the image.
#[derive(Debug, Hash, Eq, PartialEq, Copy, Clone)]
pub enum ImageColorspace {
    /// The RGB color space.
    Rgb,
    /// The luma color space.
    Luma,
    /// The CMYK color space.
    Cmyk,
}

impl ImageColorspace {
    fn num_components(&self) -> u8 {
        match self {
            ImageColorspace::Luma => 1,
            ImageColorspace::Rgb => 3,
            ImageColorspace::Cmyk => 4,
        }
    }

    fn matches_icc_profile(&self, profile: &GenericICCProfile) -> bool {
        match self {
            ImageColorspace::Rgb => matches!(profile, GenericICCProfile::Rgb(_)),
            ImageColorspace::Luma => matches!(profile, GenericICCProfile::Luma(_)),
            ImageColorspace::Cmyk => matches!(profile, GenericICCProfile::Cmyk(_)),
        }
    }
}

enum SampleSpace {
    Rgb,
    Rgba,
    Luma,
    LumaAlpha,
}

struct SampledRepr {
    color_channel: Vec<u8>,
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

/// How the image's binary streams are written to the PDF.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImageEmbedding {
    /// The original JPEG file is used as the DCT stream.
    Jpeg,
    /// The original PNG IDAT bytes are used as the Flate stream.
    Png,
    /// Decoded samples are written as new Flate streams.
    Flate,
}

impl Repr {
    fn bits_per_component(&self) -> u8 {
        match self {
            Repr::Sampled(s) => s.bits_per_component.as_u8(),
            Repr::Jpeg(_) => BitsPerComponent::Eight.as_u8(),
            Repr::Png(p) => p.bit_depth,
        }
    }
}

/// A trait for custom images, which you can use if the
/// current methods provided by krilla (JPEG/PNG/WEBP/GIF) images
/// are not suitable for your own purpose.
///
/// Note that a struct implementing this trait should be cheap to
/// hash and clone, otherwise performance might be bad!
pub trait CustomImage: Hash + Clone + Send + Sync + 'static {
    /// Return the raw bytes of the color channel.
    fn color_channel(&self) -> &[u8];
    /// Return the raw bytes of the alpha channel, if available.
    fn alpha_channel(&self) -> Option<&[u8]>;
    /// Return the bits per component of the image.
    fn bits_per_component(&self) -> BitsPerComponent;
    /// Return the dimensions of the image.
    fn size(&self) -> (u32, u32);
    /// Return the ICC profile of the image, if available.
    fn icc_profile(&self) -> Option<&[u8]>;
    /// Return the color space of the image.
    fn color_space(&self) -> ImageColorspace;
}

struct ImageMetadata {
    size: (u32, u32),
    color_space: ImageColorspace,
    has_alpha: bool,
    bits_per_component: BitsPerComponent,
    icc: Option<GenericICCProfile>,
}

struct ImageRepr {
    inner: Deferred<Result<Repr, String>>,
    metadata: ImageMetadata,
    sip: u128,
    interpolate: bool,
}

impl ImageRepr {
    fn size(&self) -> (u32, u32) {
        self.metadata.size
    }

    fn icc(&self) -> Option<GenericICCProfile> {
        self.metadata.icc.clone()
    }

    fn color_space(&self) -> ImageColorspace {
        self.metadata.color_space
    }
}

impl Debug for ImageRepr {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "ImageRepr {{..}}")
    }
}

impl Hash for ImageRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.sip.hash(state);
    }
}

impl PartialEq for ImageRepr {
    fn eq(&self, other: &Self) -> bool {
        self.sip == other.sip
    }
}

impl Eq for ImageRepr {}

/// A bitmap image.
///
/// This type is cheap to hash and clone, but expensive to create.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct Image(Arc<ImageRepr>);

impl Image {
    /// The embedding method and encoded bytes in the binary image and mask
    /// streams, before optional ASCII encoding.
    #[doc(hidden)]
    pub fn embedding(&self) -> Option<(ImageEmbedding, usize)> {
        Some(match self.0.inner.wait().as_ref().ok()? {
            Repr::Jpeg(jpeg) => (ImageEmbedding::Jpeg, jpeg.data.as_ref().len()),
            Repr::Png(png) => (ImageEmbedding::Png, png.data.len()),
            Repr::Sampled(samples) => (
                ImageEmbedding::Flate,
                samples.color_channel.len() + samples.alpha_channel.as_ref().map_or(0, Vec::len),
            ),
        })
    }

    /// Create a new bitmap image from a `.png` file.
    ///
    /// If possible, the PNG image will be embedded directly into the PDF. Otherwise,
    /// krilla falls back to decoding and then re-compressing the image.
    pub fn from_png(data: Data, interpolate: bool) -> Result<Image, String> {
        Self::read_png(data, interpolate, false)
    }

    /// Create a new bitmap image from a `.png` file without decoding its pixels.
    ///
    /// If possible, the PNG image will be embedded directly into the PDF. Otherwise,
    /// **unlike [`Image::from_png`], this method will return an error!** This is mainly useful
    /// if you want to avoid krilla from silently decoding the image.
    pub fn from_png_native(data: Data, interpolate: bool) -> Result<Image, String> {
        Self::read_png(data, interpolate, true)
    }

    fn read_png(data: Data, interpolate: bool, direct: bool) -> Result<Image, String> {
        let mut png = png::Png::read(data.as_ref()).map_err(|error| error.to_string())?;
        if direct && !png.can_embed() {
            return Err("PNG cannot be embedded without decoding".into());
        }
        let hash = data.as_ref().sip_hash();
        let metadata = png.take_metadata();
        Ok(Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || {
                png.into_repr(data.as_ref())
                    .map_err(|error| error.to_string())
            }),
            metadata,
            sip: hash,
            interpolate,
        })))
    }

    /// Create a new bitmap image from a `.jpg` file.
    pub fn from_jpeg(data: Data, interpolate: bool) -> Result<Image, String> {
        Self::read_jpeg(data, interpolate, |jpeg| {
            jpeg.icc
                .as_deref()
                .and_then(|profile| get_icc_profile_type(profile, jpeg.color_space))
        })
    }

    /// Create a new bitmap image from a `.jpg` file with custom ICC profile.
    #[doc(hidden)]
    pub fn from_jpeg_with_icc(
        data: Data,
        icc_profile: Option<Data>,
        interpolate: bool,
    ) -> Result<Image, String> {
        Self::read_jpeg(data, interpolate, |jpeg| {
            icc_profile.and_then(|profile| get_icc_profile_type(profile.as_ref(), jpeg.color_space))
        })
    }

    fn read_jpeg(
        data: Data,
        interpolate: bool,
        icc_profile: impl FnOnce(&jpeg::Jpeg) -> Option<GenericICCProfile>,
    ) -> Result<Image, String> {
        let jpeg = jpeg::Jpeg::read(data.as_ref()).map_err(|error| error.to_string())?;
        let metadata = ImageMetadata {
            size: jpeg.size,
            color_space: jpeg.color_space,
            has_alpha: false,
            bits_per_component: BitsPerComponent::Eight,
            icc: icc_profile(&jpeg),
        };
        let hash = data.as_ref().sip_hash();
        let repr = Repr::Jpeg(JpegRepr {
            data,
            invert_cmyk: jpeg.invert_cmyk,
            disable_color_transform: jpeg.disable_color_transform,
        });

        Ok(Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || Ok(repr)),
            metadata,
            sip: hash,
            interpolate,
        })))
    }

    /// Create a new bitmap image from a `.gif` file.
    pub fn from_gif(data: Data, interpolate: bool) -> Result<Image, String> {
        let hash = data.as_ref().sip_hash();
        let metadata = ImageMetadata {
            size: gif::canvas(data.as_ref()).map_err(|error| error.to_string())?,
            color_space: ImageColorspace::Rgb,
            has_alpha: true,
            bits_per_component: BitsPerComponent::Eight,
            icc: None,
        };

        Ok(Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || decode_gif(data)),
            metadata,
            sip: hash,
            interpolate,
        })))
    }

    /// Create a new bitmap image from a `.webp` file.
    ///
    /// Returns `None` if krilla was unable to parse the file.
    pub fn from_webp(data: Data, interpolate: bool) -> Result<Image, String> {
        let hash = data.as_ref().sip_hash();
        let metadata = webp_metadata(data.as_ref())?;

        Ok(Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || decode_webp(data)),
            metadata,
            sip: hash,
            interpolate,
        })))
    }

    /// Create a new image from a custom image.
    ///
    /// Panics if the dimensions of the image and the length of the
    /// data doesn't match.
    pub fn from_custom<T: CustomImage>(image: T, interpolate: bool) -> Result<Image, String> {
        let hash = (image.clone(), interpolate).sip_hash();
        let metadata = ImageMetadata {
            size: image.size(),
            color_space: image.color_space(),
            has_alpha: image.alpha_channel().is_some(),
            bits_per_component: image.bits_per_component(),
            icc: image
                .icc_profile()
                .and_then(|d| get_icc_profile_type(d, image.color_space())),
        };

        Ok(Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || {
                let bytes_per_component = (image.bits_per_component().as_u8() / 8) as u32;
                let color_channel_len = bytes_per_component
                    * image.color_space().num_components() as u32
                    * metadata.size.0
                    * metadata.size.1;
                let color_channel = image.color_channel();
                assert_eq!(color_channel.len(), color_channel_len as usize);

                let alpha_channel_len = bytes_per_component * metadata.size.0 * metadata.size.1;
                let alpha_channel = image.alpha_channel();
                if let Some(alpha_channel) = alpha_channel {
                    assert_eq!(alpha_channel.len(), alpha_channel_len as usize);
                }

                Ok(Repr::Sampled(SampledRepr {
                    color_channel: deflate_encode(color_channel),
                    alpha_channel: image.alpha_channel().map(deflate_encode),
                    bits_per_component: image.bits_per_component(),
                }))
            }),
            metadata,
            sip: hash,
            interpolate,
        })))
    }

    /// Create a new RGB image from raw RGBA pixels.
    pub fn from_rgba8(data: Vec<u8>, width: u32, height: u32) -> Self {
        let hash = data.sip_hash();
        let metadata = ImageMetadata {
            has_alpha: true,
            size: (width, height),
            bits_per_component: BitsPerComponent::Eight,
            color_space: ImageColorspace::Rgb,
            icc: None,
        };

        Self(Arc::new(ImageRepr {
            inner: Deferred::new(move || {
                let (color_channel, alpha_channel, bits_per_component) =
                    handle_image(&data, SampleSpace::Rgba, BitsPerComponent::Eight);

                Ok(Repr::Sampled(SampledRepr {
                    color_channel,
                    alpha_channel,
                    bits_per_component,
                }))
            }),
            metadata,
            sip: hash,
            interpolate: false,
        }))
    }

    /// Return the size of the image.
    pub fn size(&self) -> (u32, u32) {
        self.0.size()
    }

    fn icc(&self) -> Option<GenericICCProfile> {
        self.0.icc()
    }

    fn color_space(&self) -> ImageColorspace {
        self.0.color_space()
    }

    pub(crate) fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) {
        let soft_mask_id = self.0.metadata.has_alpha.then(|| {
            sc.register_validation_error(ValidationError::Transparency(sc.location));
            sc.new_ref()
        });

        let icc_ref = self.icc().and_then(|ic| {
            if sc
                .serialize_settings()
                .pdf_version()
                .supports_icc(ic.metadata())
                && self.color_space().matches_icc_profile(&ic)
            {
                let ref_ = match ic {
                    GenericICCProfile::Luma(l) => {
                        sc.register_cacheable(chunk_container, ICCBasedColorSpace(l))
                    }
                    GenericICCProfile::Rgb(r) => {
                        sc.register_cacheable(chunk_container, ICCBasedColorSpace(r))
                    }
                    GenericICCProfile::Cmyk(c) => {
                        sc.register_cacheable(chunk_container, ICCBasedColorSpace(c))
                    }
                };

                Some(ref_)
            } else {
                // Don't embed ICC profiles from images if the current
                // PDF version does not support it.
                None
            }
        });

        if self.0.interpolate {
            sc.register_validation_error(ValidationError::ImageInterpolation(sc.location));
        }

        let serialize_settings = sc.serialize_settings().clone();

        let cs = {
            let cs = match self.color_space() {
                ImageColorspace::Rgb => {
                    rgb::color_space(sc.serialize_settings().no_device_cs).into()
                }
                ImageColorspace::Luma => {
                    luma::color_space(sc.serialize_settings().no_device_cs).into()
                }
                ImageColorspace::Cmyk => match cmyk::color_space(&sc.serialize_settings()) {
                    None => {
                        sc.register_validation_error(ValidationError::MissingCMYKProfile);
                        crate::color::DeviceColorSpace::Cmyk.into()
                    }
                    Some(cs) => cs.into(),
                },
            };

            sc.register_colorspace(chunk_container, cs)
        };

        let supports_bit_depth = sc
            .serialize_settings()
            .configuration
            .version()
            .supports_bit_depth(self.0.metadata.bits_per_component);
        let location = sc.location;
        let chunk_settings = sc.chunk_settings();

        let chunk = Deferred::new(move || {
            if !supports_bit_depth {
                return Err(KrillaError::SixteenBitImage(self.clone(), location));
            }

            let repr = self
                .0
                .inner
                .wait()
                .as_ref()
                .map_err(|e| KrillaError::Image(self.clone(), location, e.clone()))?;

            let filter_stream = match repr {
                Repr::Sampled(s) => FilterStreamBuilder::new_from_deflated(&s.color_channel)
                    .finish(&serialize_settings),
                Repr::Jpeg(j) => FilterStreamBuilder::new_from_jpeg_data(
                    j.data.as_ref(),
                    j.disable_color_transform,
                )
                .finish(&serialize_settings),
                Repr::Png(p) => FilterStreamBuilder::new_from_png_data(
                    p.data.as_ref(),
                    p.color_type.samples() as i32,
                    p.bit_depth as i32,
                    self.size().0 as i32,
                )
                .finish(&serialize_settings),
            };
            let mask_stream = match repr {
                Repr::Sampled(sampled) => sampled.alpha_channel.as_ref().map(|data| {
                    FilterStreamBuilder::new_from_deflated(data).finish(&serialize_settings)
                }),
                Repr::Jpeg(_) | Repr::Png(_) => None,
            };
            let mask_bytes = mask_stream
                .as_ref()
                .map_or(0, |stream| stream.encoded_data().len());
            let palette_bytes = match repr {
                Repr::Png(png) => png.palette.as_ref().map_or(0, |palette| 4 * palette.len()),
                _ => 0,
            };
            // Reserve room for the stream dictionaries and trailers before
            // inserting the payloads. An append after a large stream could
            // otherwise double the allocation for this chunk.
            let stream_overhead = if mask_stream.is_some() { 512 } else { 256 };
            let mut chunk = pdf_writer::Chunk::with_settings_and_capacity(
                chunk_settings,
                filter_stream
                    .encoded_data()
                    .len()
                    .saturating_add(mask_bytes)
                    .saturating_add(palette_bytes + stream_overhead),
            );
            let alpha_mask = mask_stream.map(|mask_stream| {
                let soft_mask_id = soft_mask_id.unwrap();
                let mut s_mask = chunk.image_xobject(soft_mask_id, mask_stream.encoded_data());
                mask_stream.write_filters(s_mask.deref_mut().deref_mut());
                s_mask.width(self.size().0 as i32);
                s_mask.height(self.size().1 as i32);
                s_mask.pair(
                    Name(b"ColorSpace"),
                    // Mask color space must be device gray -- see Table 145.
                    DEVICE_GRAY.to_pdf_name(),
                );

                if self.0.interpolate {
                    s_mask.interpolate(true);
                }

                s_mask.bits_per_component(repr.bits_per_component() as i32);
                soft_mask_id
            });

            let mut image_x_object = chunk.image_xobject(root_ref, filter_stream.encoded_data());
            filter_stream.write_filters(image_x_object.deref_mut().deref_mut());
            image_x_object.width(self.size().0 as i32);
            image_x_object.height(self.size().1 as i32);

            if let Repr::Png(PngRepr {
                color_type: png::Color::Indexed,
                palette: Some(palette),
                ..
            }) = repr
            {
                set_indexed_colorspace(icc_ref, &cs, palette, image_x_object.deref_mut());
            } else if let Some(icc_ref) = icc_ref {
                image_x_object.pair(Name(b"ColorSpace"), icc_ref);
            } else {
                cs.write(image_x_object.deref_mut().insert(Name(b"ColorSpace")));
            }

            if self.0.interpolate {
                image_x_object.interpolate(true);
            }

            // Photoshop CMYK images need to be inverted, see
            // https://github.com/sile-typesetter/libtexpdf/blob/1891bee5e0b73165e4a259f910d3ea3fe1df0b42/jpegimage.c#L25-L51
            // I'm not sure if this applies to all JPEG CMYK images out there, but for now we just
            // always do it. In libtexpdf, they only seem to do it if they can find the Adobe APP
            // marker.
            if let Repr::Jpeg(j) = repr {
                if j.invert_cmyk {
                    image_x_object
                        .decode([1.0, 0.0].repeat(self.color_space().num_components() as usize));
                }
            }

            image_x_object.bits_per_component(repr.bits_per_component() as i32);
            if let Some(soft_mask_id) = alpha_mask {
                image_x_object.s_mask(soft_mask_id);
            }
            image_x_object.finish();

            Ok(chunk)
        });

        chunk_container.streams.images.push(chunk);
    }
}

fn set_indexed_colorspace(
    icc_ref: Option<Ref>,
    base: &MaybeDeviceColorSpace,
    palette: &[u8],
    target: &mut Dict,
) {
    let mut color_space = target.insert(Name(b"ColorSpace")).array();
    color_space.item(Name(b"Indexed"));

    if let Some(icc_ref) = icc_ref {
        color_space.item(icc_ref);
    } else {
        base.write(color_space.push());
    }

    color_space.item((palette.len() / 3 - 1) as i32);
    color_space.item(Str(palette));
    color_space.finish();
}

fn decode_gif(data: Data) -> Result<Repr, String> {
    let pixels = gif::decode(data.as_ref()).map_err(|error| error.to_string())?;
    let (color_channel, alpha_channel, bits_per_component) =
        handle_image(&pixels, SampleSpace::Rgba, BitsPerComponent::Eight);

    Ok(Repr::Sampled(SampledRepr {
        color_channel,
        alpha_channel,
        bits_per_component,
    }))
}

fn webp_metadata(data: &[u8]) -> Result<ImageMetadata, String> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(data))
        .map_err(|e| e.to_string().to_ascii_lowercase())?;
    let size = decoder.dimensions();
    let color_space = ImageColorspace::Rgb;
    let icc = decoder
        .icc_profile()
        .map_err(|e| e.to_string().to_ascii_lowercase())?
        .and_then(|d| get_icc_profile_type(&d, color_space));

    Ok(ImageMetadata {
        has_alpha: decoder.has_alpha(),
        bits_per_component: BitsPerComponent::Eight,
        size,
        color_space,
        icc,
    })
}

fn decode_webp(data: Data) -> Result<Repr, String> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(data.as_ref()))
        .map_err(|e| e.to_string().to_ascii_lowercase())?;
    let mut first_frame = vec![0; decoder.output_buffer_size().ok_or("image is too large")?];
    decoder
        .read_image(&mut first_frame)
        .map_err(|e| e.to_string().to_ascii_lowercase())?;

    let color_space = if decoder.has_alpha() {
        SampleSpace::Rgba
    } else {
        SampleSpace::Rgb
    };

    let (color_channel, alpha_channel, bits_per_component) =
        handle_image(&first_frame, color_space, BitsPerComponent::Eight);

    Ok(Repr::Sampled(SampledRepr {
        color_channel,
        alpha_channel,
        bits_per_component,
    }))
}

fn handle_image(
    data: &[u8],
    cs: SampleSpace,
    bits_per_component: BitsPerComponent,
) -> (Vec<u8>, Option<Vec<u8>>, BitsPerComponent) {
    let (color, alpha) = match (cs, bits_per_component) {
        (SampleSpace::Rgb | SampleSpace::Luma, _) => (deflate_encode(data), None),
        (SampleSpace::Rgba, BitsPerComponent::Eight) => deflate_image_channels::<3, 1>(data),
        (SampleSpace::Rgba, BitsPerComponent::Sixteen) => deflate_image_channels::<6, 2>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Eight) => deflate_image_channels::<1, 1>(data),
        (SampleSpace::LumaAlpha, BitsPerComponent::Sixteen) => deflate_image_channels::<2, 2>(data),
    };

    (color, alpha, bits_per_component)
}

struct ImageChannelEncoder {
    encoder: rentnerpdf_deflate::ZlibEncoder,
    buffer: Vec<u8>,
}

impl ImageChannelEncoder {
    fn new(capacity: usize) -> Self {
        Self {
            encoder: rentnerpdf_deflate::ZlibEncoder::new(),
            buffer: Vec::with_capacity(capacity),
        }
    }

    fn encode_batch(&mut self) {
        self.encoder.write(&self.buffer);
        self.buffer.clear();
    }

    fn finish(self) -> Vec<u8> {
        self.encoder.finish()
    }
}

fn deflate_image_channels<const COLOR_BYTES: usize, const ALPHA_BYTES: usize>(
    data: &[u8],
) -> (Vec<u8>, Option<Vec<u8>>) {
    let pixel_bytes = COLOR_BYTES + ALPHA_BYTES;

    let has_mask = data
        .chunks_exact(pixel_bytes)
        .any(|p| p[COLOR_BYTES..].iter().any(|&v| v != 255));

    const BATCH_BYTES: usize = 16 * 1024;
    const { assert!(BATCH_BYTES.is_multiple_of(COLOR_BYTES + ALPHA_BYTES)) };

    let mut colors = ImageChannelEncoder::new(BATCH_BYTES / pixel_bytes * COLOR_BYTES);
    let mut alphas =
        has_mask.then(|| ImageChannelEncoder::new(BATCH_BYTES / pixel_bytes * ALPHA_BYTES));

    for batch in data.chunks(BATCH_BYTES) {
        colors
            .buffer
            .resize(batch.len() / pixel_bytes * COLOR_BYTES, 0);
        let pixels = batch.chunks_exact(pixel_bytes);
        let color_chunks = colors.buffer.as_chunks_mut::<COLOR_BYTES>().0.iter_mut();
        if let Some(alphas) = &mut alphas {
            alphas
                .buffer
                .resize(batch.len() / pixel_bytes * ALPHA_BYTES, 0);
            for ((pixel, color), alpha) in pixels
                .zip(color_chunks)
                .zip(alphas.buffer.as_chunks_mut::<ALPHA_BYTES>().0)
            {
                color.copy_from_slice(&pixel[..COLOR_BYTES]);
                alpha.copy_from_slice(&pixel[COLOR_BYTES..]);
            }
        } else {
            for (pixel, color) in pixels.zip(color_chunks) {
                color.copy_from_slice(&pixel[..COLOR_BYTES]);
            }
        }

        colors.encode_batch();
        if let Some(alphas) = &mut alphas {
            alphas.encode_batch();
        }
    }

    (colors.finish(), alphas.map(ImageChannelEncoder::finish))
}

fn get_icc_profile_type(data: &[u8], color_space: ImageColorspace) -> Option<GenericICCProfile> {
    let wrapper = match color_space {
        ImageColorspace::Rgb => GenericICCProfile::Rgb(ICCProfile::new(data)?),
        ImageColorspace::Luma => GenericICCProfile::Luma(ICCProfile::new(data)?),
        ImageColorspace::Cmyk => GenericICCProfile::Cmyk(ICCProfile::new(data)?),
    };

    Some(wrapper)
}

#[cfg(test)]
mod tests {
    use crate::image::Image;
    use std::sync::Arc;

    #[test]
    fn invalid_png_image() {
        let e = Image::from_png(Arc::new(b"dfngiudfg".to_vec()).into(), false);
        assert!(e.is_err());
    }

    #[test]
    fn invalid_jpeg_image() {
        let e = Image::from_jpeg(Arc::new(b"dfngiudfg".to_vec()).into(), false);
        assert!(e.is_err());
    }
}
