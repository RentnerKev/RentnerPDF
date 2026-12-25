//! The fonts and font programs that are already loaded.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::fallback::FontQuery;
use super::program::FontProgram;
use super::standard_font::StandardFont;
use super::{CMapResolverFn, Font, FontResolverFn};
use crate::hash::FxHashMap;
use crate::interpreter::cache::{CacheKey, hash128};
use crate::interpreter::syntax::object::{Dict, Stream};

/// A cache for the fonts of a document and the font programs they use, so that each of
/// them is only loaded once.
#[derive(Clone, Default)]
pub struct FontCache<'a>(Rc<FontCacheInner<'a>>);

impl<'a> FontCache<'a> {
    /// Create a new, empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(feature = "viewer")]
    pub(crate) fn with_shared(programs: SharedProgramCache, allow_metrics_only: bool) -> Self {
        Self(Rc::new(FontCacheInner {
            fonts: RefCell::default(),
            standard_fonts: RefCell::default(),
            programs,
            allow_metrics_only,
        }))
    }

    /// Return the font described by a font dictionary.
    pub fn font(
        &self,
        dict: &Dict<'a>,
        font_resolver: &FontResolverFn,
        cmap_resolver: &CMapResolverFn,
    ) -> Option<Font<'a>> {
        let key = dict.cache_key();

        if let Some(font) = self.0.fonts.borrow().get(&key) {
            return font.clone();
        }

        let loader = FontLoader {
            programs: self.program_loader(font_resolver),
            cmap_resolver,
        };
        let font = Font::new(dict, &loader);
        self.0.fonts.borrow_mut().insert(key, font.clone());

        font
    }

    /// Return one of the 14 standard fonts.
    pub fn standard_font(
        &self,
        font: StandardFont,
        font_resolver: &FontResolverFn,
    ) -> Option<Font<'a>> {
        let key = font as u8;
        if let Some(cached) = self.0.standard_fonts.borrow().get(&key) {
            return cached.clone();
        }
        let resolved = Font::new_standard(font, &self.program_loader(font_resolver));
        self.0
            .standard_fonts
            .borrow_mut()
            .insert(key, resolved.clone());
        resolved
    }

    fn program_loader<'l>(&'l self, font_resolver: &'l FontResolverFn) -> ProgramLoader<'l> {
        ProgramLoader {
            font_resolver,
            cache: &self.0.programs,
            #[cfg(feature = "viewer")]
            allow_metrics_only: self.0.allow_metrics_only,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct SharedProgramCache(Arc<std::sync::Mutex<FxHashMap<u128, Option<FontProgram>>>>);

impl SharedProgramCache {
    /// Drops the programs that could not be loaded, so a resolver that has
    /// since received them is asked again.
    #[cfg(feature = "viewer")]
    pub(crate) fn forget_missing(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, program| program.is_some());
    }
}

#[derive(Default)]
struct FontCacheInner<'a> {
    fonts: RefCell<FxHashMap<u128, Option<Font<'a>>>>,
    standard_fonts: RefCell<FxHashMap<u8, Option<Font<'a>>>>,
    pub(super) programs: SharedProgramCache,
    #[cfg(feature = "viewer")]
    allow_metrics_only: bool,
}

pub(crate) struct FontLoader<'l> {
    pub(crate) programs: ProgramLoader<'l>,
    pub(crate) cmap_resolver: &'l CMapResolverFn,
}

pub(crate) struct ProgramLoader<'l> {
    font_resolver: &'l FontResolverFn,
    cache: &'l SharedProgramCache,
    #[cfg(feature = "viewer")]
    allow_metrics_only: bool,
}

impl ProgramLoader<'_> {
    pub(crate) fn load(&self, stream: &Stream<'_>) -> Option<FontProgram> {
        let key = hash128(&("font program", stream.cache_key()));

        self.get_or_insert_with(key, || {
            FontProgram::new(Arc::new(stream.decoded_data().ok()?.into_owned()), 0)
        })
    }

    pub(crate) fn resolve(&self, query: &FontQuery) -> Option<FontProgram> {
        let key = hash128(&("resolved font program", query));

        let program = self.get_or_insert_with(key, || {
            (self.font_resolver)(query).and_then(|(data, index)| FontProgram::new(data, index))
        });
        #[cfg(feature = "viewer")]
        let program = program.or_else(|| self.allow_metrics_only.then(FontProgram::metrics_only));
        program
    }

    fn get_or_insert_with(
        &self,
        key: u128,
        f: impl FnOnce() -> Option<FontProgram>,
    ) -> Option<FontProgram> {
        {
            let locked = self
                .cache
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(program) = locked.get(&key) {
                return program.clone();
            }
        }

        let program = f();
        self.cache
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, program.clone());

        program
    }
}
