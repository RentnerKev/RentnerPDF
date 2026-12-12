//! Colours and colour spaces.
//!
//! Colours are 8-bit device colours in RGB, grey or CMYK. When a document needs device
//! independent output (`no_device_cs`, which every PDF/A validator forces), they are written
//! in an `ICCBased` colour space with the profile of the PDF version instead of the device
//! space. CMYK colours then need `SerializeSettings::cmyk_profile`.
//!
//! EXTENSION: Separation colours are not provided; they would be a further `Color` variant
//! with a `Special` colour space next to `ColorSpace`.

use crate::pdf::configure::ValidationError;
use crate::pdf::icc::{IccBasedColorSpace, IccProfile};
use crate::pdf::serialize::Serializer;
use crate::pdf::writer::Ref;

pub(crate) const DEVICE_RGB: &[u8] = b"DeviceRGB";
pub(crate) const DEVICE_GRAY: &[u8] = b"DeviceGray";
pub(crate) const DEVICE_CMYK: &[u8] = b"DeviceCMYK";

/// A colour in one of the three device colour models.
#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub enum Color {
    /// A red, green, blue colour.
    Rgb(rgb::Color),
    /// A grey colour.
    Luma(luma::Color),
    /// A cyan, magenta, yellow, black colour.
    Cmyk(cmyk::Color),
}

impl Color {
    /// The colour components as the content stream operands they become.
    pub(crate) fn pdf_components(&self) -> Vec<f32> {
        match self {
            Self::Rgb(color) => color.to_pdf_color().to_vec(),
            Self::Luma(color) => vec![color.to_pdf_color()],
            Self::Cmyk(color) => color.to_pdf_color().to_vec(),
        }
    }

    /// The colour as RGB, if it is not subtractive.
    pub(crate) fn as_rgb(self) -> Option<rgb::Color> {
        match self {
            Self::Rgb(color) => Some(color),
            Self::Luma(color) => Some(rgb::Color::new(color.0, color.0, color.0)),
            Self::Cmyk(_) => None,
        }
    }

    /// The colour space the colour is written in, a device colour space if the document does
    /// not forbid them for everything but this colour (some viewers only read device colours
    /// in the default appearance of form fields).
    pub(crate) fn color_space_prefer_device(&self, ser: &mut Serializer) -> ColorSpace {
        match self {
            Self::Rgb(_) => rgb::color_space(false),
            Self::Luma(_) => luma::color_space(false),
            Self::Cmyk(_) => cmyk_color_space(ser),
        }
    }

    /// The colour space the colour is written in.
    pub(crate) fn color_space(&self, ser: &mut Serializer) -> ColorSpace {
        let no_device_cs = ser.settings.no_device_cs;
        match self {
            Self::Rgb(_) => rgb::color_space(no_device_cs),
            Self::Luma(_) => luma::color_space(no_device_cs),
            Self::Cmyk(_) => cmyk_color_space(ser),
        }
    }
}

pub(crate) fn cmyk_color_space(ser: &mut Serializer) -> ColorSpace {
    if ser.settings.no_device_cs {
        match ser.settings.cmyk_profile.clone() {
            Some(profile) => ColorSpace::CmykProfile(profile),
            None => {
                ser.register_validation_error(ValidationError::MissingCMYKProfile);
                ColorSpace::DeviceCmyk
            }
        }
    } else {
        ColorSpace::DeviceCmyk
    }
}

/// A colour space the output can use.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub(crate) enum ColorSpace {
    DeviceRgb,
    DeviceGray,
    DeviceCmyk,
    /// `ICCBased` with the sRGB profile of the PDF version.
    Srgb,
    /// `ICCBased` with the grey profile of the PDF version.
    Luma,
    /// `ICCBased` with the profile from the settings.
    CmykProfile(IccProfile<4>),
}

/// A colour space that is either a device name or an indirect object.
#[derive(Debug, Eq, PartialEq, Hash, Clone, Copy)]
pub(crate) enum MaybeDeviceColorSpace {
    DeviceRgb,
    DeviceGray,
    DeviceCmyk,
    ColorSpace(Ref),
}

impl MaybeDeviceColorSpace {
    /// Writes the colour space as a direct value.
    pub(crate) fn write(self, obj: crate::pdf::writer::Obj<'_>) {
        use crate::pdf::writer::Name;
        match self {
            Self::DeviceRgb => obj.primitive(Name(DEVICE_RGB)),
            Self::DeviceGray => obj.primitive(Name(DEVICE_GRAY)),
            Self::DeviceCmyk => obj.primitive(Name(DEVICE_CMYK)),
            Self::ColorSpace(reference) => obj.primitive(reference),
        }
    }
}

impl Serializer {
    /// Registers a colour space and returns how to refer to it.
    pub(crate) fn register_color_space(&mut self, space: ColorSpace) -> MaybeDeviceColorSpace {
        match space {
            ColorSpace::DeviceRgb => MaybeDeviceColorSpace::DeviceRgb,
            ColorSpace::DeviceGray => MaybeDeviceColorSpace::DeviceGray,
            ColorSpace::DeviceCmyk => MaybeDeviceColorSpace::DeviceCmyk,
            ColorSpace::Srgb => MaybeDeviceColorSpace::ColorSpace(
                self.register(IccBasedColorSpace(self.settings.pdf_version().rgb_icc())),
            ),
            ColorSpace::Luma => MaybeDeviceColorSpace::ColorSpace(
                self.register(IccBasedColorSpace(self.settings.pdf_version().grey_icc())),
            ),
            ColorSpace::CmykProfile(profile) => {
                MaybeDeviceColorSpace::ColorSpace(self.register(IccBasedColorSpace(profile)))
            }
        }
    }
}

/// Grey colours.
pub mod luma {
    use super::ColorSpace;

    /// A grey value from 0 (black) to 255 (white).
    #[derive(Debug, Hash, Eq, PartialEq, Clone, Copy, Default)]
    pub struct Color(pub(crate) u8);

    impl Color {
        /// A grey colour.
        pub const fn new(lightness: u8) -> Self {
            Self(lightness)
        }

        /// Black.
        pub const fn black() -> Self {
            Self(0)
        }

        /// White.
        pub const fn white() -> Self {
            Self(255)
        }

        pub(crate) const fn to_pdf_color(self) -> f32 {
            self.0 as f32 / 255.0
        }
    }

    impl From<Color> for super::Color {
        fn from(color: Color) -> Self {
            Self::Luma(color)
        }
    }

    pub(crate) fn color_space(no_device_cs: bool) -> ColorSpace {
        if no_device_cs {
            ColorSpace::Luma
        } else {
            ColorSpace::DeviceGray
        }
    }
}

/// CMYK colours.
pub mod cmyk {
    /// A cyan, magenta, yellow, black colour with 8-bit components.
    #[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
    pub struct Color(pub(crate) u8, pub(crate) u8, pub(crate) u8, pub(crate) u8);

    impl Color {
        /// A CMYK colour.
        pub const fn new(cyan: u8, magenta: u8, yellow: u8, black: u8) -> Self {
            Self(cyan, magenta, yellow, black)
        }

        pub(crate) const fn to_pdf_color(self) -> [f32; 4] {
            [
                self.0 as f32 / 255.0,
                self.1 as f32 / 255.0,
                self.2 as f32 / 255.0,
                self.3 as f32 / 255.0,
            ]
        }
    }

    impl Default for Color {
        fn default() -> Self {
            Self::new(0, 0, 0, 255)
        }
    }

    impl From<Color> for super::Color {
        fn from(color: Color) -> Self {
            Self::Cmyk(color)
        }
    }
}

/// RGB colours.
pub mod rgb {
    use super::ColorSpace;

    /// A red, green, blue colour with 8-bit components.
    #[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
    pub struct Color(pub(crate) u8, pub(crate) u8, pub(crate) u8);

    impl Default for Color {
        fn default() -> Self {
            Self::black()
        }
    }

    impl Color {
        /// An RGB colour.
        pub const fn new(red: u8, green: u8, blue: u8) -> Self {
            Self(red, green, blue)
        }

        /// Black.
        pub const fn black() -> Self {
            Self::new(0, 0, 0)
        }

        /// White.
        pub const fn white() -> Self {
            Self::new(255, 255, 255)
        }

        /// The red component.
        pub const fn red(&self) -> u8 {
            self.0
        }

        /// The green component.
        pub const fn green(&self) -> u8 {
            self.1
        }

        /// The blue component.
        pub const fn blue(&self) -> u8 {
            self.2
        }

        pub(crate) const fn to_pdf_color(self) -> [f32; 3] {
            [
                self.0 as f32 / 255.0,
                self.1 as f32 / 255.0,
                self.2 as f32 / 255.0,
            ]
        }
    }

    impl From<Color> for super::Color {
        fn from(color: Color) -> Self {
            Self::Rgb(color)
        }
    }

    pub(crate) fn color_space(no_device_cs: bool) -> ColorSpace {
        if no_device_cs {
            ColorSpace::Srgb
        } else {
            ColorSpace::DeviceRgb
        }
    }
}
