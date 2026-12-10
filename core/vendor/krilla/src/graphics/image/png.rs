//! PNG images for Krilla: the container is parsed by `rentnerpdf-pdf`; this adapter chooses
//! between embedding the original zlib stream and re-compressing decoded pixels.

use rentnerpdf_pdf::image::parser::RasterHeaderError;
pub(super) use rentnerpdf_pdf::image::png::Color;

use super::{
    get_icc_profile_type, handle_image, BitsPerComponent, ImageMetadata, PngRepr, Repr,
    SampleSpace, SampledRepr,
};

pub(super) struct Png {
    inner: rentnerpdf_pdf::image::png::Png,
}

impl Png {
    pub(super) fn read(source: &[u8]) -> Result<Self, RasterHeaderError> {
        Ok(Self {
            inner: rentnerpdf_pdf::image::png::Png::read(source)?,
        })
    }

    fn bits_per_component(&self) -> BitsPerComponent {
        if self.inner.header.depth == 16 {
            BitsPerComponent::Sixteen
        } else {
            BitsPerComponent::Eight
        }
    }

    pub(super) fn take_metadata(&mut self) -> ImageMetadata {
        let header = self.inner.header;
        let color_space = header.color.color_space();
        ImageMetadata {
            size: header.size,
            color_space,
            has_alpha: header.color.has_alpha() || self.inner.transparency.is_some(),
            bits_per_component: self.bits_per_component(),
            icc: self
                .inner
                .icc_profile
                .take()
                .and_then(|profile| get_icc_profile_type(&profile, color_space)),
        }
    }

    pub(super) fn can_embed(&self) -> bool {
        self.inner.can_embed()
    }

    pub(super) fn into_repr(self, _source: &[u8]) -> Result<Repr, RasterHeaderError> {
        let bits_per_component = self.bits_per_component();
        let header = self.inner.header;
        if self.inner.can_embed() {
            return Ok(Repr::Png(PngRepr {
                data: self.inner.idat,
                bit_depth: header.depth,
                color_type: header.color,
                palette: self
                    .inner
                    .palette
                    .filter(|_| header.color == Color::Indexed),
            }));
        }
        let decoded = self.inner.decode()?;
        let space = match (header.color, self.inner.transparency.is_some()) {
            (Color::Luma, false) => SampleSpace::Luma,
            (Color::LumaAlpha, _) | (Color::Luma, true) => SampleSpace::LumaAlpha,
            (Color::Rgb | Color::Indexed, false) => SampleSpace::Rgb,
            (Color::Rgba, _) | (Color::Rgb | Color::Indexed, true) => SampleSpace::Rgba,
        };
        let (color_channel, alpha_channel, bits_per_component) =
            handle_image(&decoded, space, bits_per_component);
        Ok(Repr::Sampled(SampledRepr {
            color_channel,
            alpha_channel,
            bits_per_component,
        }))
    }
}
