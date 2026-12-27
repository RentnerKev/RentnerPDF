//! The engine's fonts as immutable sets: registering a font after the
//! engine was created builds a new set (copy on write, the parsed faces are
//! shared) and swaps it in, so a render keeps the set it started with while
//! later renders see the new font. Font ids only grow, so the shaped-run
//! cache stays valid across sets; converted SVGs, whose text depends on the
//! whole set, are cached per set generation (see `assets::cache`).

use std::fmt;
use std::sync::Arc;

use crate::error::Error;
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::error::ErrorCode;
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::fonts::webfont::{UnpackError, WebFont};
use crate::limits::Limits;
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
}

impl FontSet {
    pub(crate) fn new(engine: u64, generation: u64, mut registry: FontRegistry) -> Self {
        registry.publish_snapshot(engine, generation);
        Self {
            state: Arc::new(State {
                engine,
                generation,
                registry,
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

/// The font file in `data`, which a web font packs. The limit applies to the
/// file and to the unpacked font; `index` names the font in errors.
#[cfg(not(rentnerpdf_layout_viewer))]
pub(super) fn unpack(limits: &Limits, data: Vec<u8>, index: usize) -> Result<Vec<u8>, Error> {
    limits.check_font_size(data.len(), index)?;
    let Some(format) = WebFont::of(&data) else {
        return Ok(data);
    };
    format
        .unpack(&data, limits.max_font_bytes)
        .map_err(|error| match error {
            UnpackError::Damaged => Error::new(
                ErrorCode::UnsupportedFont,
                format!("font {index} is a damaged {format} file"),
            ),
            UnpackError::TooLarge(bytes) => Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "font {index} has {bytes} bytes when it is unpacked, the limit is {}",
                    limits.max_font_bytes
                ),
            ),
        })
}

/// The viewer lays out with the fonts that the engine unpacked.
#[cfg(rentnerpdf_layout_viewer)]
pub(super) fn unpack(limits: &Limits, data: Vec<u8>, index: usize) -> Result<Vec<u8>, Error> {
    limits.check_font_size(data.len(), index)?;
    Ok(data)
}
