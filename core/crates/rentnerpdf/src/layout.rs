//! Interim layout: text paragraphs stacked top to bottom at the full page
//! width, continuing on a new page when a line does not fit. Phase 1 step 4
//! replaces it with block/flex layout and the region protocol from Spike A
//! (D-03); the display list stays.

use crate::display::{DisplayItem, DisplayList, DisplayPage};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, Orientation, Page, TextNode};
use crate::limits::Limits;
use crate::text::{FontRegistry, ParagraphStyle, Typesetter};

pub(crate) fn layout(
    document: &Document,
    fonts: &FontRegistry,
    limits: &Limits,
) -> Result<DisplayList, Error> {
    let mut typesetter = Typesetter::new(fonts);
    let mut pages = Vec::with_capacity(document.pages.len());
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        let mut texts = Vec::new();
        collect_texts(
            &page.children,
            &path,
            document.meta.lang.as_deref(),
            &mut texts,
        );
        let (width, height) = dimensions(page);
        let mut flow = Flow::new(width, height);
        for text in texts {
            // Defaults until `className` styles arrive (Phase 1 step 3).
            let style = ParagraphStyle {
                max_width: width,
                language: text.lang.map(str::to_owned),
                ..ParagraphStyle::default()
            };
            let paragraph = typesetter
                .paragraph(&text.node.text, &style)
                .map_err(|error| error.at(text.path.clone()))?;
            for line in paragraph.lines() {
                // A line that does not fit moves to a new page, unless the page
                // is still empty: then it overflows, so layout always progresses.
                if flow.y + line.height() > height && flow.y > 0.0 {
                    push_page(&mut pages, flow.finish(), limits)?;
                    flow = Flow::new(width, height);
                }
                let baseline = flow.y + line.baseline();
                flow.items.extend(
                    paragraph
                        .glyph_runs(line, 0.0, baseline)
                        .into_iter()
                        .map(DisplayItem::Glyphs),
                );
                flow.y += line.height();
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

/// A text node with its IR path and inherited language.
struct TextItem<'a> {
    path: String,
    node: &'a TextNode,
    lang: Option<&'a str>,
}

/// Text nodes in document order; `lang` is inherited from views and the
/// document metadata.
fn collect_texts<'a>(
    children: &'a [Node],
    parent: &str,
    lang: Option<&'a str>,
    out: &mut Vec<TextItem<'a>>,
) {
    for (index, node) in children.iter().enumerate() {
        let path = format!("{parent}.children[{index}]");
        match node {
            Node::Text(text) => out.push(TextItem {
                path,
                node: text,
                lang: text.lang.as_deref().or(lang),
            }),
            Node::View(view) => {
                collect_texts(&view.children, &path, view.lang.as_deref().or(lang), out);
            }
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
