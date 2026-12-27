//! The options of the engine and its statistics.

use std::num::NonZeroUsize;

use crate::assets;
use crate::limits::Limits;
use crate::style::ThemeOptions;
use crate::text::{DEFAULT_MAX_RUNS, FontFallbackRule};

/// Options for [`Engine::new`](crate::Engine::new).
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    /// TrueType, OpenType, WOFF2 or WOFF font files. The first one's family is
    /// the default family; every font serves as fallback for characters other
    /// fonts lack.
    pub fonts: Vec<Vec<u8>>,
    /// Fonts for families that `fonts` does not define, such as the Noto Sans
    /// family bundled with the npm package (D-21). Their first family is the
    /// default family when `fonts` is empty.
    pub default_fonts: Vec<Vec<u8>>,
    /// Registered fallback families by script and language. The explicit
    /// `font-family` stack comes first, then matching rules (most specific
    /// language first), then the implicit default and registration order.
    pub font_fallback: Vec<FontFallbackRule>,
    pub limits: Limits,
    /// Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
    /// `UNSUPPORTED_CLASS` into [`ErrorCode::UnsupportedClass`](crate::ErrorCode::UnsupportedClass)
    /// errors, and in tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT`
    /// into [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument)
    /// errors; `IGNORED_VARIANT` and `NO_EFFECT` stay warnings.
    pub strict: bool,
    pub cache: CacheOptions,
    /// The app theme on top of the built-in Tailwind theme (D-22). Problems
    /// in it never fail [`Engine::new`](crate::Engine::new); they are [`Engine::theme_warnings`](crate::Engine::theme_warnings).
    pub theme: ThemeOptions,
    /// Threads of a native engine; WebAssembly renders on the calling
    /// thread.
    pub threads: Threads,
}

/// How many threads a native engine uses: at most this many renders run at
/// the same time on [`Engine::spawn`](crate::Engine::spawn), and each render hands independent
/// work (shaping the paragraphs of a document) to a pool of this size. The
/// output is the same for every thread count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Threads {
    /// One per available core ([`std::thread::available_parallelism`]).
    #[default]
    Auto,
    Count(NonZeroUsize),
}

impl Threads {
    /// The thread count; always 1 on WebAssembly.
    #[must_use]
    pub fn resolve(self) -> usize {
        if cfg!(target_arch = "wasm32") {
            return 1;
        }
        match self {
            Self::Auto => std::thread::available_parallelism().map_or(1, NonZeroUsize::get),
            Self::Count(count) => count.get(),
        }
    }
}

/// Sizes of the engine-scoped caches. They never change the output: a
/// render with a cold, a warm or a disabled cache produces the same bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheOptions {
    /// Approximate memory for decoded images by content (D-11), so repeated
    /// renders and repeated assets reuse them; least recently used images
    /// go first. `0` disables the cache. Default: 64 MiB.
    pub max_image_bytes: usize,
    /// Shaped runs of text (up to 256 bytes each: labels, table cells,
    /// short lines), found by font, script, language, features and text, so
    /// a repeated text is shaped once per engine; runs not used for a while
    /// go first. `0` disables the cache. Default: 16,384 runs (about 4 MiB
    /// for runs of 20 characters).
    pub max_shaped_runs: usize,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            max_image_bytes: assets::DEFAULT_MAX_BYTES,
            max_shaped_runs: DEFAULT_MAX_RUNS,
        }
    }
}

/// What [`Engine::stats`](crate::Engine::stats) reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct EngineStats {
    /// Runs in the shaped-run cache.
    pub shaped_runs: usize,
    /// Runs found in the cache since the engine was created.
    pub shaped_run_hits: u64,
    /// Cacheable runs that had to be shaped.
    pub shaped_run_misses: u64,
    /// Approximate memory of the cached images, SVGs and letterhead PDFs.
    pub image_cache_bytes: usize,
    /// Renders running right now, on any thread.
    pub renders_active: usize,
    /// Jobs of [`Engine::spawn`](crate::Engine::spawn) waiting for a render thread.
    pub renders_queued: usize,
}
