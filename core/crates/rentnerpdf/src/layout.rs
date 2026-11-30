//! Interim layout: text lines stacked top to bottom inside the page padding,
//! continuing on a new page when a page is full. Phase 1 step 4 replaces it
//! with block/flex layout and the region protocol from Spike A (D-03); the
//! display list stays.

use crate::display::{DisplayItem, DisplayList, DisplayPage, Fill, FilledRect, GlyphRun};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, TextNode};
use crate::limits::Limits;
use crate::style::{DocumentStyles, LineHeight, PageStyle, Rgba, TextStyle};
use crate::text::{FontRegistry, shape};

pub(crate) fn layout(
    document: &Document,
    styles: &DocumentStyles,
    fonts: &FontRegistry,
    limits: &Limits,
) -> Result<DisplayList, Error> {
    let mut pages = Vec::with_capacity(document.pages.len());
    for (index, (page, style)) in document.pages.iter().zip(&styles.pages).enumerate() {
        let path = format!("pages[{index}]");
        let mut texts = Vec::new();
        collect_texts(&page.children, &path, &mut texts);
        let (width, height) = page.dimensions();
        let mut flow = Flow::new(width, height, style);
        for ((text_path, text), text_style) in texts.into_iter().zip(&style.texts) {
            let font = fonts.default_font().ok_or_else(|| {
                Error::new(
                    ErrorCode::FontNotFound,
                    "no font is registered; pass font files to the engine",
                )
                .at(text_path.clone())
            })?;
            let face = fonts.face(font).ok_or_else(|| {
                Error::new(ErrorCode::Internal, "registered font is missing").at(text_path.clone())
            })?;
            let TextStyle {
                font_size,
                line_height,
                color,
            } = *text_style;
            let content_height = (face.ascent + face.descent) * font_size;
            let line_height = match line_height {
                LineHeight::Normal => content_height,
                LineHeight::Points(points) => points,
            };
            // CSS half-leading: the font's ascent + descent box is centred in the line.
            let half_leading = (line_height - content_height) / 2.0;
            for line in text.text.split('\n') {
                let line = line.strip_suffix('\r').unwrap_or(line);
                if flow.y + line_height > flow.bottom && flow.has_content {
                    push_page(&mut pages, flow.finish(), limits)?;
                    flow = Flow::new(width, height, style);
                }
                if !line.is_empty() {
                    let glyphs = shape(face, line).map_err(|error| error.at(text_path.clone()))?;
                    flow.items.push(DisplayItem::Glyphs(GlyphRun {
                        font,
                        size: font_size,
                        x: flow.x,
                        baseline: flow.y + half_leading + face.ascent * font_size,
                        fill: fill(color),
                        text: line.to_owned(),
                        glyphs,
                    }));
                }
                flow.has_content = true;
                flow.y += line_height;
            }
        }
        push_page(&mut pages, flow.finish(), limits)?;
    }
    Ok(DisplayList { pages })
}

fn fill(color: Rgba) -> Fill {
    Fill {
        r: color.r,
        g: color.g,
        b: color.b,
        opacity: color.a,
    }
}

/// Text nodes in document order with their IR paths.
fn collect_texts<'a>(children: &'a [Node], parent: &str, out: &mut Vec<(String, &'a TextNode)>) {
    for (index, node) in children.iter().enumerate() {
        let path = format!("{parent}.children[{index}]");
        match node {
            Node::Text(text) => out.push((path, text)),
            Node::View(view) => collect_texts(&view.children, &path, out),
        }
    }
}

fn push_page(
    pages: &mut Vec<DisplayPage>,
    page: DisplayPage,
    limits: &Limits,
) -> Result<(), Error> {
    if pages.len() >= limits.max_pages {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("layout needs more than {} pages", limits.max_pages),
        ));
    }
    pages.push(page);
    Ok(())
}

/// One page being filled; each page of a page template repeats its
/// background and padding.
struct Flow {
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    bottom: f32,
    has_content: bool,
    items: Vec<DisplayItem>,
}

impl Flow {
    fn new(width: f32, height: f32, style: &PageStyle) -> Self {
        let mut items = Vec::new();
        if let Some(background) = style.background {
            items.push(DisplayItem::Rect(FilledRect {
                x: 0.0,
                y: 0.0,
                width,
                height,
                fill: fill(background),
            }));
        }
        Self {
            width,
            height,
            x: style.padding.left,
            y: style.padding.top,
            bottom: height - style.padding.bottom,
            has_content: false,
            items,
        }
    }

    fn finish(self) -> DisplayPage {
        DisplayPage {
            width: self.width,
            height: self.height,
            items: self.items,
        }
    }
}
