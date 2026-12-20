//! Substitutes for the 14 standard fonts, which a PDF may use without
//! embedding them (ISO 32000-1, 9.6.2.2).
//!
//! The viewer bundles no font programs. Pages ask for a substitute when they
//! use a standard font, or a simple font the PDF only names, and the host
//! supplies the program afterwards. Until then such text is not drawn.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::interpreter::font::{FontData, FontQuery, StandardFont};
use crate::interpreter::{FontResolverFn, is_font_program};
use crate::viewer::Error;

/// The substitute font programs that the npm package ships, by slot. Bit `n`
/// of [`Document::missing_standard_fonts`](crate::viewer::Document::missing_standard_fonts)
/// stands for slot `n`.
pub const STANDARD_FONT_FILES: [&str; 14] = [
    "FoxitSans.pfb",
    "FoxitSansBold.pfb",
    "FoxitSansItalic.pfb",
    "FoxitSansBoldItalic.pfb",
    "FoxitFixed.pfb",
    "FoxitFixedBold.pfb",
    "FoxitFixedItalic.pfb",
    "FoxitFixedBoldItalic.pfb",
    "FoxitSerif.pfb",
    "FoxitSerifBold.pfb",
    "FoxitSerifItalic.pfb",
    "FoxitSerifBoldItalic.pfb",
    "FoxitSymbol.pfb",
    "FoxitDingbats.pfb",
];

/// Far above the substitutes' 30 KB.
const MAX_PROGRAM_BYTES: usize = 1024 * 1024;

fn slot(font: StandardFont) -> usize {
    match font {
        StandardFont::Helvetica => 0,
        StandardFont::HelveticaBold => 1,
        StandardFont::HelveticaOblique => 2,
        StandardFont::HelveticaBoldOblique => 3,
        StandardFont::Courier => 4,
        StandardFont::CourierBold => 5,
        StandardFont::CourierOblique => 6,
        StandardFont::CourierBoldOblique => 7,
        StandardFont::TimesRoman => 8,
        StandardFont::TimesBold => 9,
        StandardFont::TimesItalic => 10,
        StandardFont::TimesBoldItalic => 11,
        StandardFont::Symbol => 12,
        StandardFont::ZapfDingBats => 13,
    }
}

/// The substitutes supplied so far and the ones pages asked for in vain.
#[derive(Default)]
pub(super) struct StandardFonts {
    programs: Mutex<[Option<FontData>; STANDARD_FONT_FILES.len()]>,
    missing: AtomicU32,
}

impl StandardFonts {
    /// Answers queries for standard fonts with their substitutes.
    pub(super) fn resolver(self: &Arc<Self>) -> FontResolverFn {
        let fonts = Arc::clone(self);
        Arc::new(move |query| match query {
            FontQuery::Standard(font) => fonts.get(slot(*font)),
            // Fonts of other kinds keep the application's resolver.
            FontQuery::Fallback(_) => None,
        })
    }

    fn get(&self, slot: usize) -> Option<(FontData, u32)> {
        let programs = self.programs.lock().unwrap_or_else(PoisonError::into_inner);
        let program = programs[slot].clone();
        if program.is_none() {
            self.missing.fetch_or(1 << slot, Ordering::Relaxed);
        }
        program.map(|data| (data, 0))
    }

    pub(super) fn missing(&self) -> u32 {
        self.missing.load(Ordering::Relaxed)
    }

    pub(super) fn insert(&self, slot: usize, program: Vec<u8>) -> Result<(), Error> {
        if slot >= STANDARD_FONT_FILES.len() {
            return Err(Error::UnsupportedFont);
        }
        if program.len() > MAX_PROGRAM_BYTES {
            return Err(Error::Limit);
        }
        let data: FontData = Arc::new(program);
        if !is_font_program(&data) {
            return Err(Error::UnsupportedFont);
        }
        self.programs.lock().unwrap_or_else(PoisonError::into_inner)[slot] = Some(data);
        self.missing.fetch_and(!(1 << slot), Ordering::Relaxed);
        Ok(())
    }
}
