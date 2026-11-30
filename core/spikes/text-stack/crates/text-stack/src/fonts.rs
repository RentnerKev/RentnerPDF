//! Font files used by the corpus, loaded from memory.
//!
//! Fonts are fetched by `web/spikes/text-stack/fetch-fonts.ts` and never read
//! from the system, as in a WASM or serverless deployment.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::model::FontId;

/// Corpus fonts, in the order they are registered.
pub const CORPUS_FONTS: [&str; 8] = [
    "NotoSans-Regular.ttf",
    "NotoSerif-Regular.ttf",
    "NotoNaskhArabic-Regular.ttf",
    "NotoSansHebrew-Regular.ttf",
    "NotoSansDevanagari-Regular.ttf",
    "NotoSansThai-Regular.ttf",
    "NotoSansSC-Regular.otf",
    "NotoColorEmoji.ttf",
];

pub const SANS: FontId = FontId(0);
pub const SERIF: FontId = FontId(1);
pub const ARABIC: FontId = FontId(2);
pub const HEBREW: FontId = FontId(3);
pub const DEVANAGARI: FontId = FontId(4);
pub const THAI: FontId = FontId(5);
pub const CJK: FontId = FontId(6);
pub const EMOJI: FontId = FontId(7);

/// The fallback stack used by every corpus sample after its primary font.
pub const FALLBACKS: [FontId; 7] = [SANS, ARABIC, HEBREW, DEVANAGARI, THAI, CJK, EMOJI];

#[derive(Clone)]
pub struct FontFile {
    pub name: &'static str,
    pub data: Arc<Vec<u8>>,
}

/// In-memory font registry shared by both variants and the PDF writer.
#[derive(Clone)]
pub struct FontLibrary {
    files: Vec<FontFile>,
}

impl FontLibrary {
    /// Directory that `web/spikes/text-stack/fetch-fonts.ts` downloads into.
    pub fn default_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fonts")
    }

    /// Loads the corpus fonts, or explains how to fetch them.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let mut files = Vec::with_capacity(CORPUS_FONTS.len());
        for name in CORPUS_FONTS {
            let path = dir.join(name);
            let data = std::fs::read(&path).map_err(|error| {
                format!(
                    "cannot read {}: {error}. Run `bun web/spikes/text-stack/fetch-fonts.ts` first.",
                    path.display()
                )
            })?;
            files.push(FontFile {
                name,
                data: Arc::new(data),
            });
        }
        Ok(Self { files })
    }

    pub fn load_default() -> Result<Self, String> {
        Self::load(&Self::default_dir())
    }

    /// Fonts handed in as bytes (WASM, tests).
    pub fn from_memory(files: Vec<FontFile>) -> Self {
        Self { files }
    }

    pub fn get(&self, id: FontId) -> &FontFile {
        &self.files[id.0 as usize]
    }

    pub fn files(&self) -> &[FontFile] {
        &self.files
    }
}
