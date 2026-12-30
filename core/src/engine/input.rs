//! What a render call takes and returns.

use std::borrow::Cow;

use super::fonts::FontSet;
use crate::cancel::CancelToken;
use crate::diagnostic::{ImageDiagnostic, WrapDiagnostic};
use crate::ir::DataChannel;
use crate::progress::ProgressSink;
use crate::warning::Warning;

/// What [`Engine::render`](crate::Engine::render) renders: UTF-8 IR JSON or the React path's
/// [markup](crate::markup), and the asset buffers its nodes reference by
/// index (image nodes' `asset`). Assets travel next to the document, never
/// inside it (D-06).
///
/// ```
/// use rentnerpdf::{InputFormat, RenderInput};
///
/// let json = br#"{"v":1,"pages":[{}]}"#;
/// let plain = RenderInput::from(json);
/// let with_assets = RenderInput::new(json).with_assets(vec![vec![0x89, b'P', b'N', b'G']]);
/// assert_eq!(plain.ir(), with_assets.ir());
///
/// let markup = RenderInput::markup(b"<rpdf-document><rpdf-page></rpdf-page></rpdf-document>");
/// assert_eq!(markup.format(), InputFormat::Markup);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderInput<'a> {
    pub(super) ir: Cow<'a, [u8]>,
    pub(super) assets: Vec<Vec<u8>>,
    pub(super) format: InputFormat,
    pub(super) channel: Option<DataChannel>,
    pub(super) cancel: Option<CancelToken>,
    pub(super) progress: Option<ProgressSink>,
    pub(super) fonts: Option<FontSet>,
    /// The PDF is a page view of the live preview, not a finished file.
    pub(super) is_preview: bool,
}

/// How the document of a [`RenderInput`] is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InputFormat {
    /// IR JSON (D-06).
    #[default]
    Json,
    /// The markup `@rentnerkev/pdf/react` renders with React (D-09).
    Markup,
}

impl<'a> RenderInput<'a> {
    /// IR JSON without assets.
    #[must_use]
    pub fn new(ir: &'a [u8]) -> Self {
        Self {
            ir: Cow::Borrowed(ir),
            assets: Vec::new(),
            format: InputFormat::Json,
            channel: None,
            cancel: None,
            progress: None,
            fonts: None,
            is_preview: false,
        }
    }

    /// React markup without assets (see [`crate::markup`]).
    #[must_use]
    pub fn markup(markup: &'a [u8]) -> Self {
        Self {
            format: InputFormat::Markup,
            ..Self::new(markup)
        }
    }

    /// Takes ownership of the document buffer. Bindings use this to release
    /// their copy as soon as the JSON or markup has been decoded.
    #[must_use]
    pub fn owned(bytes: Vec<u8>, format: InputFormat) -> RenderInput<'static> {
        RenderInput {
            ir: Cow::Owned(bytes),
            format,
            ..RenderInput::new(&[])
        }
    }

    /// The asset buffers, in the order image nodes' `asset` indices refer to.
    #[must_use]
    pub fn with_assets(mut self, assets: Vec<Vec<u8>>) -> Self {
        self.assets = assets;
        self
    }

    /// Markup only: where the columnar channel's buffers are among the
    /// assets, for the cells of data-driven tables. JSON documents carry
    /// it in their `channel` field; rendering JSON with a channel here is
    /// an error.
    #[must_use]
    pub fn with_channel(mut self, channel: DataChannel) -> Self {
        self.channel = Some(channel);
        self
    }

    /// Cancels the render when `token` is cancelled: it stops at its next
    /// page or paragraph with [`ErrorCode::Aborted`](crate::ErrorCode::Aborted).
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = Some(token);
        self
    }

    /// Reports the render's progress to `sink`: its stage, its pages and an
    /// estimated fraction, see [`ProgressSink`]. The output stays the same.
    ///
    /// **Experimental:** exempt from SemVer in 1.x until promoted: the
    /// stages and their shares of the fraction may change.
    #[must_use]
    pub fn with_progress(mut self, sink: ProgressSink) -> Self {
        self.progress = Some(sink);
        self
    }

    /// Renders with `fonts`, a set the same engine returned from
    /// [`Engine::fonts`](crate::Engine::fonts) earlier, instead of the fonts the engine has when
    /// the render starts. Bindings that queue renders for a thread take the
    /// set when the render is called, so a font registered meanwhile does
    /// not change the output. A set of another engine fails the render with
    /// [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument).
    ///
    /// **Experimental:** exempt from SemVer in 1.x until promoted, like
    /// [`FontSet`].
    #[must_use]
    pub fn with_fonts(mut self, fonts: FontSet) -> Self {
        self.fonts = Some(fonts);
        self
    }

    /// The document bytes: IR JSON or markup, see [`RenderInput::format`].
    #[must_use]
    pub fn ir(&self) -> &[u8] {
        &self.ir
    }

    #[must_use]
    pub fn assets(&self) -> &[Vec<u8>] {
        &self.assets
    }

    #[cfg(feature = "live-preview")]
    pub(crate) fn take_assets(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.assets)
    }

    /// For the PDF that the live preview shows instead of its draw list.
    #[cfg(feature = "live-preview")]
    pub(crate) fn for_preview(self) -> Self {
        Self {
            is_preview: true,
            ..self
        }
    }

    /// A copy that borrows the document and has no assets.
    #[cfg(feature = "live-preview")]
    pub(crate) fn without_assets(&self) -> RenderInput<'_> {
        RenderInput {
            ir: Cow::Borrowed(&self.ir),
            assets: Vec::new(),
            format: self.format,
            channel: self.channel,
            cancel: self.cancel.clone(),
            progress: self.progress.clone(),
            fonts: self.fonts.clone(),
            is_preview: self.is_preview,
        }
    }

    #[must_use]
    pub fn format(&self) -> InputFormat {
        self.format
    }

    #[must_use]
    pub fn cancel_token(&self) -> Option<&CancelToken> {
        self.cancel.as_ref()
    }

    #[must_use]
    pub fn progress_sink(&self) -> Option<&ProgressSink> {
        self.progress.as_ref()
    }
}

/// IR JSON without assets, for example `&json` or `json.as_bytes()`.
impl<'a, T: AsRef<[u8]> + ?Sized> From<&'a T> for RenderInput<'a> {
    fn from(ir: &'a T) -> Self {
        Self::new(ir.as_ref())
    }
}

/// The result of [`Engine::render_detailed`](crate::Engine::render_detailed).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderOutput {
    pub pdf: Vec<u8>,
    pub page_count: usize,
    /// Problems the engine worked around, in document order; a problem that
    /// repeats (the same class on many nodes) is reported once, at its first node.
    pub warnings: Vec<Warning>,
    /// Why content moved to another page or was forced onto one, in the
    /// order pagination met them.
    pub diagnostics: Vec<WrapDiagnostic>,
    /// Raster placements, in output page and drawing order.
    pub image_diagnostics: Vec<ImageDiagnostic>,
}
