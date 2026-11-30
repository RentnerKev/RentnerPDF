//! Styling a whole IR document: each node's class list and typed `style`
//! through the cascade, inheritance from page to view to text, and warnings
//! with IR paths. `strict` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and
//! `UNSUPPORTED_CLASS` into errors.
//!
//! The interim layout reads page padding and background plus the inherited
//! text properties; Phase 1 step 4 extends the output with the box tree.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use super::StyleSystem;
use super::color::Rgba;
use super::computed::ComputedStyle;
use super::decl::{Direction, LineHeight as SpecifiedLineHeight};
use super::inline;
use super::units::Length;
use super::variant::NodeContext;
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, Style};
use crate::warning::{Warning, WarningCode};

/// Tailwind's preflight sets `line-height: 1.5` on the root element.
const ROOT_LINE_HEIGHT: f32 = 1.5;

/// The style of a node without `className` and `style`.
static UNSTYLED: LazyLock<Arc<ComputedStyle>> = LazyLock::new(Arc::default);

/// What layout needs from styling, per page in document order.
pub(crate) struct DocumentStyles {
    pub(crate) pages: Vec<PageStyle>,
}

pub(crate) struct PageStyle {
    /// Page padding (the page margins) in points.
    pub(crate) padding: Sides,
    pub(crate) background: Option<Rgba>,
    /// Styles of the page's text nodes in document order.
    pub(crate) texts: Vec<TextStyle>,
}

/// Resolved lengths per side, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Sides {
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    pub(crate) left: f32,
}

/// The line height of a text node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LineHeight {
    /// `normal`: from the font's metrics.
    Normal,
    Points(f32),
}

/// Inherited text properties of one text node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextStyle {
    pub(crate) font_size: f32,
    pub(crate) line_height: LineHeight,
    pub(crate) color: Rgba,
}

/// Inherited properties as CSS computes them: a unitless line height
/// inherits as a multiplier, a length as an absolute value.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Inherited {
    font_size: f32,
    line_height: InheritedLineHeight,
    color: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum InheritedLineHeight {
    Normal,
    Multiplier(f32),
    Points(f32),
}

impl Inherited {
    /// The child's inherited values after applying its computed style.
    fn child(&self, style: &ComputedStyle) -> Self {
        let font_size = style.font_size.map_or(self.font_size, |size| {
            // `%` and `em` in `font-size` refer to the parent's font size.
            let points = size.resolve(self.font_size, self.font_size);
            if points.is_finite() {
                points.max(0.0)
            } else {
                self.font_size
            }
        });
        let line_height = match style.line_height {
            None => self.line_height,
            Some(SpecifiedLineHeight::Normal) => InheritedLineHeight::Normal,
            Some(SpecifiedLineHeight::Multiplier(multiplier)) => {
                InheritedLineHeight::Multiplier(multiplier)
            }
            // `%` and `em` in `line-height` refer to the element's own font size.
            Some(SpecifiedLineHeight::Length(length)) => {
                InheritedLineHeight::Points(length.resolve(font_size, font_size).max(0.0))
            }
        };
        let color = style
            .color
            .map_or(self.color, |color| color.resolve(self.color));
        Self {
            font_size,
            line_height,
            color,
        }
    }

    fn text_style(&self) -> TextStyle {
        TextStyle {
            font_size: self.font_size,
            line_height: match self.line_height {
                InheritedLineHeight::Normal => LineHeight::Normal,
                InheritedLineHeight::Multiplier(multiplier) => {
                    LineHeight::Points(multiplier * self.font_size)
                }
                InheritedLineHeight::Points(points) => LineHeight::Points(points),
            },
            color: self.color,
        }
    }
}

/// Styles every page and text node of `document`.
///
/// # Errors
///
/// In `strict` mode, the first `UNKNOWN_CLASS`, `INVALID_VALUE` or
/// `UNSUPPORTED_CLASS` problem as an [`ErrorCode::UnsupportedClass`] error.
pub(crate) fn style_document(
    document: &Document,
    system: &StyleSystem,
    strict: bool,
) -> Result<(DocumentStyles, Vec<Warning>), Error> {
    let mut styler = Styler {
        system,
        strict,
        warnings: Vec::new(),
        reported: HashSet::new(),
    };
    let root = Inherited {
        font_size: system.theme().units().root_font_size_pt,
        line_height: InheritedLineHeight::Multiplier(ROOT_LINE_HEIGHT),
        color: Rgba::BLACK,
    };
    let count = document.pages.len();
    let mut pages = Vec::with_capacity(count);
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        let context = NodeContext::new(index, count, Direction::Ltr);
        let style = styler.node(
            page.class_name.as_deref(),
            page.style.as_ref(),
            &context,
            &path,
        )?;
        let inherited = root.child(&style);
        let (width, _) = page.dimensions();
        // Percentages refer to the page width, `em` to the page's font size.
        let side = |length: Option<Length>| {
            length.map_or(0.0, |length| {
                let points = length.resolve(width, inherited.font_size);
                if points.is_finite() {
                    points.max(0.0)
                } else {
                    0.0
                }
            })
        };
        let padding = Sides {
            top: side(style.padding.top),
            right: side(style.padding.right),
            bottom: side(style.padding.bottom),
            left: side(style.padding.left),
        };
        let background = style
            .background_color
            .map(|color| color.resolve(inherited.color))
            .filter(|color| color.a > 0.0);
        let mut texts = Vec::new();
        styler.children(&page.children, &path, &inherited, &mut texts)?;
        pages.push(PageStyle {
            padding,
            background,
            texts,
        });
    }
    Ok((DocumentStyles { pages }, styler.warnings))
}

struct Styler<'s> {
    system: &'s StyleSystem,
    strict: bool,
    warnings: Vec<Warning>,
    /// Reported problems, so a class repeated on 10,000 rows warns once.
    reported: HashSet<(WarningCode, String, String)>,
}

impl Styler<'_> {
    fn children(
        &mut self,
        children: &[Node],
        parent_path: &str,
        parent: &Inherited,
        texts: &mut Vec<TextStyle>,
    ) -> Result<(), Error> {
        let count = children.len();
        for (index, child) in children.iter().enumerate() {
            let path = format!("{parent_path}.children[{index}]");
            let context = NodeContext::new(index, count, Direction::Ltr);
            match child {
                Node::View(view) => {
                    let style = self.node(
                        view.class_name.as_deref(),
                        view.style.as_ref(),
                        &context,
                        &path,
                    )?;
                    let inherited = parent.child(&style);
                    self.children(&view.children, &path, &inherited, texts)?;
                }
                Node::Text(text) => {
                    let style = self.node(
                        text.class_name.as_deref(),
                        text.style.as_ref(),
                        &context,
                        &path,
                    )?;
                    texts.push(parent.child(&style).text_style());
                }
            }
        }
        Ok(())
    }

    /// The computed style of one node from its class list and typed style.
    fn node(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        path: &str,
    ) -> Result<Arc<ComputedStyle>, Error> {
        let class_list = class_name.map(|class_name| self.system.class_list(class_name));
        if let Some(class_list) = &class_list {
            for issue in class_list.issues() {
                let warning = Warning::new(issue.code, issue.message.clone())
                    .at(path)
                    .with_class(issue.class.as_ref())
                    .with_suggestion(issue.suggestion.clone());
                self.report(warning, issue.class.as_ref())?;
            }
        }
        let inline = match style {
            Some(style) => {
                let (decls, issues) = inline::declarations(style, self.system.theme());
                for issue in issues {
                    let warning = Warning::new(WarningCode::InvalidValue, issue.message)
                        .at(format!("{path}.style.{}", issue.property));
                    self.report(warning, issue.property)?;
                }
                decls
            }
            None => Vec::new(),
        };
        Ok(match (class_list, inline.is_empty()) {
            (Some(class_list), true) => class_list.resolve(context),
            (Some(class_list), false) => Arc::new(class_list.compute(context, &inline)),
            (None, false) => Arc::new(self.system.class_list("").compute(context, &inline)),
            (None, true) => Arc::clone(&UNSTYLED),
        })
    }

    fn report(&mut self, warning: Warning, source: &str) -> Result<(), Error> {
        if self.strict && warning.code().is_strict_error() {
            let mut error = Error::new(ErrorCode::UnsupportedClass, warning.detail());
            if let Some(path) = warning.path() {
                error = error.at(path);
            }
            return Err(error);
        }
        let key = (
            warning.code(),
            source.to_owned(),
            warning.message().to_owned(),
        );
        if self.reported.insert(key) {
            self.warnings.push(warning);
        }
        Ok(())
    }
}
