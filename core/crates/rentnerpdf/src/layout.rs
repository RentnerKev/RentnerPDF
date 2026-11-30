//! Interim layout: text paragraphs stacked top to bottom inside the page
//! padding, continuing on a new page when a line does not fit. Phase 1 step 4
//! replaces it with block/flex layout and the region protocol from Spike A
//! (D-03); the display list stays.

use crate::display::{DisplayItem, DisplayList, DisplayPage, Fill, FilledRect};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, TextNode};
use crate::limits::Limits;
use crate::style::{DocumentStyles, LineHeight, PageStyle, Rgba, TextStyle};
use crate::text::{FontRegistry, LineHeight as TextLineHeight, ParagraphStyle, Typesetter};

pub(crate) fn layout(
    document: &Document,
    styles: &DocumentStyles,
    fonts: &FontRegistry,
    limits: &Limits,
) -> Result<DisplayList, Error> {
    let mut typesetter = Typesetter::new(fonts);
    let mut pages = Vec::with_capacity(document.pages.len());
    for (index, (page, page_style)) in document.pages.iter().zip(&styles.pages).enumerate() {
        let path = format!("pages[{index}]");
        let mut texts = Vec::new();
        collect_texts(
            &page.children,
            &path,
            document.meta.lang.as_deref(),
            &mut texts,
        );
        let (width, height) = page.dimensions();
        let padding = page_style.padding;
        let content_width = (width - padding.left - padding.right).max(0.0);
        let mut flow = Flow::new(width, height, page_style);
        for (text, text_style) in texts.into_iter().zip(&page_style.texts) {
            // A zero font size draws nothing, as in CSS.
            if text_style.paragraph.font_size <= 0.0 {
                continue;
            }
            let style = paragraph_style(text_style, content_width, text.lang, fonts);
            let paragraph = typesetter
                .paragraph(&text.node.text, &style)
                .map_err(|error| error.at(text.path.clone()))?;
            let color = fill(text_style.color);
            for line in paragraph.lines() {
                // A line that does not fit moves to a new page, unless the page
                // is still empty: then it overflows, so layout always progresses.
                if flow.y + line.height() > flow.bottom && flow.has_content {
                    push_page(&mut pages, flow.finish(), limits)?;
                    flow = Flow::new(width, height, page_style);
                }
                let baseline = flow.y + line.baseline();
                flow.items.extend(
                    paragraph
                        .glyph_runs(line, flow.x, baseline, color)
                        .into_iter()
                        .map(DisplayItem::Glyphs),
                );
                flow.has_content = true;
                flow.y += line.height();
            }
        }
        push_page(&mut pages, flow.finish(), limits)?;
    }
    Ok(DisplayList { pages })
}

/// The text pipeline's style for a text node: its class and typed styles plus
/// the line width and language. `line-height: normal` uses the ascent and
/// descent of the paragraph's primary font, as browsers do.
fn paragraph_style(
    text: &TextStyle,
    max_width: f32,
    language: Option<&str>,
    fonts: &FontRegistry,
) -> ParagraphStyle {
    let mut style = ParagraphStyle {
        max_width,
        language: language.map(str::to_owned),
        ..text.paragraph.clone()
    };
    style.line_height = match text.line_height {
        LineHeight::Points(points) => TextLineHeight::Points(points),
        LineHeight::Normal => fonts
            .font_chain(&style)
            .first()
            .and_then(|primary| fonts.face(*primary))
            .map_or(TextLineHeight::default(), |face| {
                TextLineHeight::Points((face.ascent + face.descent) * style.font_size)
            }),
    };
    style
}

fn fill(color: Rgba) -> Fill {
    Fill {
        r: color.r,
        g: color.g,
        b: color.b,
        opacity: color.a,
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
