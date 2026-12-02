//! The engine's fonts as immutable sets: registering a font after the
//! engine was created builds a new set (copy on write, the parsed faces are
//! shared) and swaps it in, so a render keeps the set it started with while
//! later renders see the new font. Font ids only grow, so the shaped-run
//! cache stays valid across sets; parsed SVGs, whose text depends on the
//! whole set, are cached per set generation (see `assets::cache`).

use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::assets::SvgFonts;
use crate::text::{FaceInfo, FontRegistry};

/// The fonts of an [`Engine`](crate::Engine) at one point in time: the fonts
/// it was created with and every font registered until then. Clones share
/// the set; it never changes.
///
/// [`Engine::fonts`](crate::Engine::fonts) returns the current set, and
/// [`RenderInput::with_fonts`](crate::RenderInput::with_fonts) pins a render
/// to an earlier one, so a font registered while the render waits for a
/// thread does not change its output.
///
/// **Experimental:** exempt from SemVer in 1.x until promoted.
///
/// ```
/// use rentnerpdf::{Engine, EngineOptions};
///
/// let engine = Engine::new(EngineOptions::default())?;
/// let before = engine.fonts();
/// assert_eq!(before.faces().len(), 0);
/// assert_eq!(engine.fonts(), before);
/// # Ok::<(), rentnerpdf::Error>(())
/// ```
#[derive(Clone)]
pub struct FontSet {
    state: Arc<State>,
}

struct State {
    /// The engine the set belongs to.
    engine: u64,
    /// Counts the registrations of that engine; 0 for an engine without
    /// fonts.
    generation: u64,
    registry: FontRegistry,
    /// The set as SVG text sees it, built for the first SVG.
    svg: OnceLock<SvgFonts>,
}

impl FontSet {
    pub(crate) fn new(engine: u64, generation: u64, registry: FontRegistry) -> Self {
        Self {
            state: Arc::new(State {
                engine,
                generation,
                registry,
                svg: OnceLock::new(),
            }),
        }
    }

    /// What the engine read from every font of the set, in registration
    /// order (the order of [`FontId`](crate::text::FontId)).
    pub fn faces(&self) -> impl ExactSizeIterator<Item = &FaceInfo> {
        self.state.registry.infos()
    }

    pub(crate) fn engine(&self) -> u64 {
        self.state.engine
    }

    pub(crate) fn generation(&self) -> u64 {
        self.state.generation
    }

    pub(crate) fn registry(&self) -> &FontRegistry {
        &self.state.registry
    }

    /// The set's fonts as SVG text sees them.
    pub(crate) fn svg(&self) -> &SvgFonts {
        self.state
            .svg
            .get_or_init(|| SvgFonts::new(&self.state.registry))
    }
}

/// Two sets are equal when they are the same set.
impl PartialEq for FontSet {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state)
    }
}

impl Eq for FontSet {}

impl fmt::Debug for FontSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontSet")
            .field("generation", &self.state.generation)
            .field("faces", &self.state.registry.infos().len())
            .finish_non_exhaustive()
    }
}
