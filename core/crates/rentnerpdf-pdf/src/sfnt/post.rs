//! The `post` table: PostScript information and glyph names.

use super::ReadError;
use super::read::{Array, field, read};

/// The `post` table.
#[derive(Clone, Copy)]
pub struct Post<'a>(&'a [u8]);

impl<'a> Post<'a> {
    /// The size of the header that all versions share.
    const SIZE: usize = 32;
    /// Version 1.0: the glyphs are the standard Macintosh glyphs.
    pub const VERSION_1_0: u32 = 0x0001_0000;
    /// Version 2.0: names by index into the standard ones and the table's own.
    pub const VERSION_2_0: u32 = 0x0002_0000;
    /// Version 2.5: deprecated offsets into the standard names.
    pub const VERSION_2_5: u32 = 0x0002_5000;
    /// Version 3.0: no glyph names.
    pub const VERSION_3_0: u32 = 0x0003_0000;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The version as a 16.16 number, such as [`Post::VERSION_2_0`].
    pub fn version(&self) -> u32 {
        field(self.0, 0)
    }

    /// The italic angle in degrees counter-clockwise from vertical, as a
    /// 16.16 fixed-point number.
    pub fn italic_angle(&self) -> i32 {
        field(self.0, 4)
    }

    /// The position of the top of the underline.
    pub fn underline_position(&self) -> i16 {
        field(self.0, 8)
    }

    /// The thickness of the underline.
    pub fn underline_thickness(&self) -> i16 {
        field(self.0, 10)
    }

    /// Nonzero if the font is monospaced.
    pub fn is_fixed_pitch(&self) -> u32 {
        field(self.0, 12)
    }

    /// Whether the version has major version 2, which states a glyph count.
    fn is_version_2(&self) -> bool {
        self.version() >> 16 == 2
    }

    /// The glyph count of version 2.
    fn num_glyphs(&self) -> Option<u16> {
        self.is_version_2().then(|| read(self.0, 32)).flatten()
    }

    /// The number of glyphs with a name: 258 for version 1.0, the glyph
    /// count of version 2.0, and 0 for other versions.
    pub fn num_names(&self) -> usize {
        match self.version() {
            Self::VERSION_1_0 => STANDARD_GLYPH_NAMES.len(),
            Self::VERSION_2_0 => usize::from(self.num_glyphs().unwrap_or_default()),
            _ => 0,
        }
    }

    /// The name index of `glyph` in version 2: below 258 a standard name,
    /// else one of [`Post::strings`]. `None` for other versions and when the
    /// indices run past the table.
    pub fn glyph_name_index(&self, glyph: usize) -> Option<u16> {
        let count = usize::from(self.num_glyphs()?);
        Array::<u16>::new(self.0, 34, count).get(glyph)
    }

    /// The names that version 2 stores itself, in order. A name that is not
    /// ASCII is `None`, and the list ends at a name that runs past the table.
    pub fn strings(self) -> impl Iterator<Item = Option<&'a str>> + 'a {
        let mut data = self.string_data();
        std::iter::from_fn(move || {
            let len = usize::from(*data.first()?);
            let name = data.get(1..=len)?;
            data = data.get(len + 1..).unwrap_or_default();
            Some(
                name.is_ascii()
                    .then(|| std::str::from_utf8(name).ok())
                    .flatten(),
            )
        })
    }

    /// The name of `glyph`, a standard one or one the table stores.
    pub fn glyph_name(&self, glyph: u16) -> Option<&'a str> {
        let glyph = usize::from(glyph);
        match self.version() {
            Self::VERSION_1_0 => STANDARD_GLYPH_NAMES.get(glyph).copied(),
            Self::VERSION_2_0 => {
                let index = usize::from(self.glyph_name_index(glyph)?);
                match index.checked_sub(STANDARD_GLYPH_NAMES.len()) {
                    Some(index) => self.strings().nth(index).flatten(),
                    None => STANDARD_GLYPH_NAMES.get(index).copied(),
                }
            }
            _ => None,
        }
    }

    /// The Pascal strings after the name indices of version 2.
    fn string_data(&self) -> &'a [u8] {
        if !self.is_version_2() {
            return &[];
        }
        let count = usize::from(self.num_glyphs().unwrap_or_default());
        self.0.get(34 + 2 * count..).unwrap_or_default()
    }
}

/// The names of the 258 standard Macintosh glyphs, which `post` versions 1
/// and 2 refer to by index.
#[rustfmt::skip]
pub static STANDARD_GLYPH_NAMES: [&str; 258] = [
    ".notdef", ".null", "nonmarkingreturn", "space", "exclam", "quotedbl", "numbersign", "dollar",
    "percent", "ampersand", "quotesingle", "parenleft", "parenright", "asterisk", "plus", "comma",
    "hyphen", "period", "slash", "zero", "one", "two", "three", "four", "five", "six", "seven",
    "eight", "nine", "colon", "semicolon", "less", "equal", "greater", "question", "at", "A", "B",
    "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U",
    "V", "W", "X", "Y", "Z", "bracketleft", "backslash", "bracketright", "asciicircum",
    "underscore", "grave", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n",
    "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "braceleft", "bar", "braceright",
    "asciitilde", "Adieresis", "Aring", "Ccedilla", "Eacute", "Ntilde", "Odieresis", "Udieresis",
    "aacute", "agrave", "acircumflex", "adieresis", "atilde", "aring", "ccedilla", "eacute",
    "egrave", "ecircumflex", "edieresis", "iacute", "igrave", "icircumflex", "idieresis", "ntilde",
    "oacute", "ograve", "ocircumflex", "odieresis", "otilde", "uacute", "ugrave", "ucircumflex",
    "udieresis", "dagger", "degree", "cent", "sterling", "section", "bullet", "paragraph",
    "germandbls", "registered", "copyright", "trademark", "acute", "dieresis", "notequal", "AE",
    "Oslash", "infinity", "plusminus", "lessequal", "greaterequal", "yen", "mu", "partialdiff",
    "summation", "product", "pi", "integral", "ordfeminine", "ordmasculine", "Omega", "ae",
    "oslash", "questiondown", "exclamdown", "logicalnot", "radical", "florin", "approxequal",
    "Delta", "guillemotleft", "guillemotright", "ellipsis", "nonbreakingspace", "Agrave", "Atilde",
    "Otilde", "OE", "oe", "endash", "emdash", "quotedblleft", "quotedblright", "quoteleft",
    "quoteright", "divide", "lozenge", "ydieresis", "Ydieresis", "fraction", "currency",
    "guilsinglleft", "guilsinglright", "fi", "fl", "daggerdbl", "periodcentered", "quotesinglbase",
    "quotedblbase", "perthousand", "Acircumflex", "Ecircumflex", "Aacute", "Edieresis", "Egrave",
    "Iacute", "Icircumflex", "Idieresis", "Igrave", "Oacute", "Ocircumflex", "apple", "Ograve",
    "Uacute", "Ucircumflex", "Ugrave", "dotlessi", "circumflex", "tilde", "macron", "breve",
    "dotaccent", "ring", "cedilla", "hungarumlaut", "ogonek", "caron", "Lslash", "lslash",
    "Scaron", "scaron", "Zcaron", "zcaron", "brokenbar", "Eth", "eth", "Yacute", "yacute", "Thorn",
    "thorn", "minus", "multiply", "onesuperior", "twosuperior", "threesuperior", "onehalf",
    "onequarter", "threequarters", "franc", "Gbreve", "gbreve", "Idotaccent", "Scedilla",
    "scedilla", "Cacute", "cacute", "Ccaron", "ccaron", "dcroat",
];
