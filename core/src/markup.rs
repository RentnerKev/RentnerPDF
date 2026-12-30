//! The markup of the React path (D-09): `@rentnerkev/pdf/react` renders its
//! components with `react-dom/static` to a small dialect of custom elements,
//! and this module turns that markup into the same [`Document`] the JSON IR
//! describes. Everything after decoding (validation, styling, layout,
//! writing) is shared with JSON input.
//!
//! ```html
//! <rpdf-document title="Invoice"><rpdf-page size="A4" class="p-page">
//!   <rpdf-slot name="footer"><rpdf-text>Page <rpdf-page-number></rpdf-page-number></rpdf-text></rpdf-slot>
//!   <rpdf-view class="flex gap-4"><rpdf-text class="text-sm">No. <!-- -->2026-0815</rpdf-text></rpdf-view>
//! </rpdf-page></rpdf-document>
//! ```
//!
//! The dialect is what React 19's server renderer writes for custom
//! elements, restricted to a fixed vocabulary:
//!
//! - Elements `rpdf-document`, `rpdf-page`, `rpdf-slot` (a page's `header`,
//!   `footer`, `first.header` … `last.footer`), `rpdf-view`, `rpdf-list-item`,
//!   `rpdf-text`, `rpdf-span`,
//!   `rpdf-image`, `rpdf-svg`, `rpdf-table`, `rpdf-row`, `rpdf-cell` and the
//!   placeholders `rpdf-page-number`, `rpdf-page-reference`, `rpdf-total-pages`
//!   and `rpdf-marker`. Any other element is an error. Attributes are the IR
//!   fields in kebab case
//!   (`class` for `className`, `style-json` for `style`, `cell-class-name`,
//!   …): strings as they are, booleans as `""`/`"true"`/`"false"`, integers
//!   in decimal, structured values as JSON read with the JSON IR's rules.
//!   Images, SVGs and letterheads reference asset buffers (`asset="0"`).
//! - `name="value"` attributes in double quotes, the character references
//!   React writes plus `&apos;`, `&nbsp;` and numeric ones.
//! - Comments are ignored, so text around React's `<!-- -->` separators
//!   merges; the markers React writes for failed or pending Suspense
//!   boundaries (`<!--$!-->`, `<!--$?-->`) are
//!   [`ErrorCode::IncompleteRender`].
//! - The tree rules of the own JSX runtime: blank text between boxes is
//!   ignored and other text belongs into `rpdf-text`; a cell with only text
//!   and placeholders gets one text node; a header or footer with several
//!   nodes gets a view around them. In a list item, text between other nodes
//!   gets a text node; with `inline="true"`, its `rpdf-text` children and
//!   links are runs of that text.
//!
//! Decoding is iterative and bounded by the [`Limits`]: the input size, the
//! nesting depth and the number of nodes are checked while reading.

mod build;
mod element;
mod lexer;
mod values;

pub use build::DebugPath;

use crate::error::{Error, ErrorCode};
use crate::ir::Document;
use crate::limits::Limits;

/// Decodes markup into a document without checking it against assets or
/// validating its fields; [`Engine::render`](crate::Engine::render) with
/// [`RenderInput::markup`](crate::RenderInput::markup) does both.
///
/// ```
/// use rentnerpdf::Limits;
/// use rentnerpdf::ir::{Node, TextContent};
///
/// let markup = b"<rpdf-document><rpdf-page><rpdf-text>No. <!-- -->42</rpdf-text></rpdf-page></rpdf-document>";
/// let document = rentnerpdf::markup::to_document(markup, &Limits::default())?;
/// let Some(Node::Text(text)) = document.pages[0].children.first() else { unreachable!() };
/// assert_eq!(text.text, TextContent::Plain("No. 42".to_owned()));
/// # Ok::<(), rentnerpdf::Error>(())
/// ```
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] for
/// markup outside the dialect, [`ErrorCode::IncompleteRender`] for React's
/// markers of an incomplete render and [`ErrorCode::LimitExceeded`]
/// beyond the limits.
pub fn to_document(markup: &[u8], limits: &Limits) -> Result<Document, Error> {
    let source = source(markup, limits)?;
    build::Builder::new(source, limits, false).run()
}

/// The IR path of every element with a `debug` attribute, which React's
/// development build adds so that engine errors, warnings and wrap
/// diagnostics can be traced back to components. When the markup is
/// invalid, the paths read before the problem are returned.
///
/// ```
/// use rentnerpdf::Limits;
///
/// let markup = br#"<rpdf-document><rpdf-page debug="1"><rpdf-view debug="2"></rpdf-view></rpdf-page></rpdf-document>"#;
/// let paths = rentnerpdf::markup::debug_paths(markup, &Limits::default());
/// assert_eq!(paths[1].path, "pages[0].children[0]");
/// assert_eq!(paths[1].debug, "2");
/// ```
#[must_use]
pub fn debug_paths(markup: &[u8], limits: &Limits) -> Vec<DebugPath> {
    let Ok(source) = source(markup, limits) else {
        return Vec::new();
    };
    let mut builder = build::Builder::new(source, limits, true);
    // An invalid document keeps the paths read before the problem.
    let _ = builder.run();
    builder.take_debug()
}

/// The markup as text, within the input limit.
fn source<'a>(markup: &'a [u8], limits: &Limits) -> Result<&'a str, Error> {
    if markup.len() > limits.max_input_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "input has {} bytes, the limit is {}",
                markup.len(),
                limits.max_input_bytes
            ),
        ));
    }
    std::str::from_utf8(markup).map_err(|error| {
        Error::new(
            ErrorCode::InvalidDocument,
            format!("the markup is not UTF-8 (byte {})", error.valid_up_to()),
        )
    })
}
