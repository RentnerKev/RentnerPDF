//! Interim layout: text lines stacked top to bottom, continuing on a new page
//! when a page is full. Phase 1 step 4 replaces it with block/flex layout and
//! the region protocol from Spike A (D-03); the display list stays.

use crate::display::{DisplayItem, DisplayList, DisplayPage, GlyphRun};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, Orientation, Page, TextNode};
use crate::limits::Limits;
use crate::text::{FontRegistry, shape};

/// 16 px, the browser default font size.
const FONT_SIZE: f32 = 12.0;
/// Tailwind's preflight line height.
const LINE_HEIGHT: f32 = 1.5;

pub(crate) fn layout(
    document: &Document,
    fonts: &FontRegistry,
    limits: &Limits,
) -> Result<DisplayList, Error> {
    let mut pages = Vec::with_capacity(document.pages.len());
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        let mut texts = Vec::new();
        collect_texts(&page.children, &path, &mut texts);
        let (width, height) = dimensions(page);
        let mut flow = Flow::new(width, height);
        for (text_path, text) in texts {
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
            let line_height = FONT_SIZE * LINE_HEIGHT;
            // CSS half-leading: the font's ascent + descent box is centred in the line.
            let half_leading = (line_height - (face.ascent + face.descent) * FONT_SIZE) / 2.0;
            for line in text.text.split('\n') {
                let line = line.strip_suffix('\r').unwrap_or(line);
                if flow.y + line_height > height && !flow.items.is_empty() {
                    push_page(&mut pages, flow.finish(), limits)?;
                    flow = Flow::new(width, height);
                }
                if !line.is_empty() {
                    let glyphs = shape(face, line).map_err(|error| error.at(text_path.clone()))?;
                    flow.items.push(DisplayItem::Glyphs(GlyphRun {
                        font,
                        size: FONT_SIZE,
                        x: 0.0,
                        baseline: flow.y + half_leading + face.ascent * FONT_SIZE,
                        text: line.to_owned(),
                        glyphs,
                    }));
                }
                flow.y += line_height;
            }
        }
        push_page(&mut pages, flow.finish(), limits)?;
    }
    Ok(DisplayList { pages })
}

fn dimensions(page: &Page) -> (f32, f32) {
    let (width, height) = page.size.dimensions();
    match page.orientation {
        Orientation::Portrait => (width, height),
        Orientation::Landscape => (height, width),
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

struct Flow {
    width: f32,
    height: f32,
    y: f32,
    items: Vec<DisplayItem>,
}

impl Flow {
    fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            y: 0.0,
            items: Vec::new(),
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
