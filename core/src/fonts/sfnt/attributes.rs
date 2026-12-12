//! The weight, width and slant of a font's default instance.

use super::{FontRef, Head, Os2};

/// The weight, width and slant of a font's default instance, as `OS/2`
/// states them or, without `OS/2`, as `head` flags them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attributes {
    /// The width as a factor of the normal width: 0.5 to 2.
    pub stretch: f32,
    /// Whether the glyphs slant.
    pub style: Style,
    /// The weight, 400 for regular and 700 for bold.
    pub weight: f32,
}

/// The slant of a font.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Style {
    /// Upright glyphs.
    #[default]
    Normal,
    /// Italic glyphs.
    Italic,
    /// Slanted glyphs, with the italic angle of `post` in degrees.
    Oblique(Option<f32>),
}

impl Default for Attributes {
    fn default() -> Self {
        Self {
            stretch: 1.0,
            style: Style::Normal,
            weight: 400.0,
        }
    }
}

impl Attributes {
    /// The attributes of `font`.
    pub fn new(font: &FontRef<'_>) -> Self {
        if let Ok(os2) = font.os2() {
            Self::from_os2(os2, font)
        } else if let Ok(head) = font.head() {
            Self::from_head(head)
        } else {
            Self::default()
        }
    }

    fn from_os2(os2: Os2<'_>, font: &FontRef<'_>) -> Self {
        // Like Skia, width classes out of 1 to 9 are clamped.
        let stretch = match os2.us_width_class() {
            0..=1 => 0.5,
            2 => 0.625,
            3 => 0.75,
            4 => 0.875,
            5 => 1.0,
            6 => 1.125,
            7 => 1.25,
            8 => 1.5,
            _ => 2.0,
        };
        let selection = os2.fs_selection();
        let style = if selection & Os2::ITALIC != 0 {
            Style::Italic
        } else if selection & Os2::OBLIQUE != 0 {
            let angle = font.post().ok().map(|post| post.italic_angle());
            Style::Oblique(angle.map(|angle| (f64::from(angle) / 65536.0) as f32))
        } else {
            Style::Normal
        };
        Self {
            stretch,
            style,
            // Variable fonts may state weights out of 1 to 1000.
            weight: f32::from(os2.us_weight_class()),
        }
    }

    fn from_head(head: Head<'_>) -> Self {
        let style = head.mac_style();
        Self {
            stretch: 1.0,
            style: if style & 0x2 != 0 {
                Style::Italic
            } else {
                Style::Normal
            },
            weight: if style & 0x1 != 0 { 700.0 } else { 400.0 },
        }
    }
}
