//! Text and link regions in viewer coordinates.

mod forms;
mod links;
pub(super) mod outline;
mod text;

use std::sync::Arc;

use crate::display::LinkTarget;
use crate::geometry::Rect;
use crate::interpreter::{Context, InterpreterCache, TransformExt, interpret_page};
use crate::pdf::syntax::content_work;

use super::{Document, Error};
pub use forms::{FieldOption, FieldRegion, FieldType};

const MAX_CONTENT_WORK: u64 = 128 * 1024 * 1024;
const MAX_LAYOUT_OPERATIONS: usize = 1_000_000;
const MAX_REGION_BYTES: usize = 64 * 1024;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_LINK_BYTES: usize = 1024 * 1024;
const MAX_TEXT_RUNS: usize = 20_000;
const MAX_LINKS: usize = 4096;
#[cfg(all(target_arch = "wasm32", target_os = "unknown", not(rentnerpdf_wasm)))]
const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;

/// Selectable text and clickable links on a page, in unscaled viewer points.
#[derive(Debug, Default)]
pub struct PageContent {
    /// Text in document content order.
    pub text: Vec<TextRegion>,
    /// Links in annotation order.
    pub links: Vec<LinkRegion>,
    /// Interactive widgets on the page.
    pub fields: Vec<FieldRegion>,
}

/// Unicode text with its origin and dimensions in viewer coordinates.
#[derive(Debug)]
pub struct TextRegion {
    /// The text represented by the region.
    pub text: String,
    /// The unrotated rectangle. Its origin is the rotation center.
    pub rect: Rect,
    /// Clockwise rotation in degrees.
    pub angle: f64,
}

/// A clickable area and its destination.
#[derive(Debug)]
pub struct LinkRegion {
    /// Area in top-left page coordinates.
    pub rect: Rect,
    /// Where the link navigates.
    pub destination: LinkDestination,
}

/// A supported link action.
#[derive(Debug)]
pub enum LinkDestination {
    /// An HTTP, HTTPS, mail or telephone URI.
    Uri(Arc<str>),
    /// An internal jump to a zero-based page, with an optional top offset in points.
    Page {
        /// Physical page index, starting at zero.
        index: usize,
        /// Vertical offset from the top of that page in viewer points.
        top: Option<f64>,
    },
}

#[derive(Default)]
pub(super) struct Collector {
    content: PageContent,
    text_bytes: usize,
    link_bytes: usize,
    layout_operations: usize,
}

impl Collector {
    pub(super) fn charge_layout(&mut self, operations: usize) -> Result<(), Error> {
        self.layout_operations = self.layout_operations.saturating_add(operations);
        if self.layout_operations > MAX_LAYOUT_OPERATIONS {
            return Err(Error::Limit);
        }
        Ok(())
    }

    pub(super) fn text(&mut self, text: String, rect: Rect, angle: f64) -> Result<(), Error> {
        if !valid_rect(rect) || !angle.is_finite() || text.trim().is_empty() {
            return Ok(());
        }
        self.text_bytes = self.text_bytes.saturating_add(text.len());
        if text.len() > MAX_REGION_BYTES
            || self.text_bytes > MAX_TEXT_BYTES
            || self.content.text.len() >= MAX_TEXT_RUNS
        {
            return Err(Error::Limit);
        }
        self.content.text.push(TextRegion { text, rect, angle });
        Ok(())
    }

    pub(super) fn link(
        &mut self,
        rect: Rect,
        destination: LinkDestination,
        page_size: (f64, f64),
    ) -> Result<(), Error> {
        let Some(rect) = clipped_rect(rect, page_size) else {
            return Ok(());
        };
        if let LinkDestination::Uri(href) = &destination {
            self.link_bytes = self.link_bytes.saturating_add(href.len());
        }
        if self.link_bytes > MAX_LINK_BYTES || self.content.links.len() >= MAX_LINKS {
            return Err(Error::Limit);
        }
        self.content.links.push(LinkRegion { rect, destination });
        Ok(())
    }

    pub(super) fn finish(self) -> PageContent {
        self.content
    }
}

fn clipped_rect(rect: Rect, page_size: (f64, f64)) -> Option<Rect> {
    if !rect.is_finite() {
        return None;
    }
    let rect = Rect::new(
        rect.x0.max(0.0),
        rect.y0.max(0.0),
        rect.x1.min(page_size.0),
        rect.y1.min(page_size.1),
    );
    valid_rect(rect).then_some(rect)
}

pub(super) fn uri(href: &str) -> Option<LinkDestination> {
    if href.len() > MAX_REGION_BYTES {
        return None;
    }
    let LinkTarget::Uri(uri) = crate::navigation::link_target(href.trim())? else {
        return None;
    };
    Some(LinkDestination::Uri(crate::navigation::ascii_uri(&uri)))
}

fn valid_rect(rect: Rect) -> bool {
    [rect.x0, rect.x1, rect.y0, rect.y1]
        .iter()
        .all(|coordinate| coordinate.abs() <= 1.0e9)
        && rect.width() > 0.0
        && rect.height() > 0.0
}

impl Document {
    /// Extract selectable text and supported links from a zero-based PDF page.
    pub fn page_content(&self, index: usize) -> Result<PageContent, Error> {
        let size = self.page_size(index).ok_or(Error::PageNotFound)?;
        content_work(&self.indexed, index, MAX_CONTENT_WORK, &self.parse, true)
            .map_err(|_| Error::Limit)?;
        let page = self.pdf.page(index).ok_or(Error::InvalidPdf)?;
        let transform = page.initial_transform(true).to_kurbo();
        let mut context = Context::new(
            transform,
            Rect::new(0.0, 0.0, size.0, size.1),
            &InterpreterCache::for_text(),
            page.xref(),
            self.settings.clone(),
        );
        let mut extractor = text::Extractor::default();
        interpret_page(&page, &mut context, &mut extractor);
        let mut collector = extractor.finish()?;
        links::collect(self, index, transform, size, &mut collector)?;
        let mut content = collector.finish();
        content.fields = forms::collect(self, index, transform, size)?;
        Ok(content)
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown", not(rentnerpdf_wasm)))]
pub(super) fn encode(content: PageContent) -> Result<Vec<u8>, Error> {
    use std::fmt::Write as _;

    let mut json = String::from("{\"text\":[");
    for (index, region) in content.text.into_iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        json.push_str("{\"text\":");
        json_string(&mut json, &region.text);
        json_rect(&mut json, region.rect);
        if region.angle.abs() > 0.0001 {
            let _ = write!(json, ",\"angle\":{}", region.angle);
        }
        json.push('}');
        if json.len() > MAX_JSON_BYTES {
            return Err(Error::Limit);
        }
    }
    json.push_str("],\"links\":[");
    for (index, link) in content.links.into_iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        match link.destination {
            LinkDestination::Uri(href) => {
                json.push_str("{\"href\":");
                json_string(&mut json, &href);
            }
            LinkDestination::Page { index, top } => {
                let _ = write!(json, "{{\"page\":{index}");
                if let Some(top) = top {
                    let _ = write!(json, ",\"top\":{top}");
                }
            }
        }
        json_rect(&mut json, link.rect);
        json.push('}');
        if json.len() > MAX_JSON_BYTES - 2 {
            return Err(Error::Limit);
        }
    }
    json.push_str("],\"fields\":[");
    for (index, field) in content.fields.into_iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        json_field(&mut json, field)?;
        if json.len() > MAX_JSON_BYTES - 2 {
            return Err(Error::Limit);
        }
    }
    json.push_str("]}");
    if json.len() > MAX_JSON_BYTES {
        return Err(Error::Limit);
    }
    Ok(json.into_bytes())
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown", not(rentnerpdf_wasm)))]
fn json_field(out: &mut String, field: FieldRegion) -> Result<(), Error> {
    use std::fmt::Write as _;

    let field_type = match field.field_type {
        FieldType::Text => "text",
        FieldType::Checkbox => "checkbox",
        FieldType::Radio => "radio",
        FieldType::Select => "select",
    };
    let _ = write!(out, "{{\"type\":\"{field_type}\",\"name\":");
    json_string(out, &field.name);
    out.push_str(",\"value\":");
    json_string(out, &field.value);
    json_rect(out, field.rect);
    for (key, value) in [("label", field.label), ("exportValue", field.export_value)] {
        if let Some(value) = value {
            let _ = write!(out, ",\"{key}\":");
            json_string(out, &value);
        }
    }
    for (key, enabled) in [
        ("readOnly", field.read_only),
        ("required", field.required),
        ("multiline", field.multiline),
        ("password", field.password),
        ("editable", field.editable),
        ("list", field.list),
        ("noToggleToOff", field.no_toggle_to_off),
    ] {
        if enabled {
            let _ = write!(out, ",\"{key}\":true");
        }
    }
    if let Some(maximum) = field.max_length {
        let _ = write!(out, ",\"maxLength\":{maximum}");
    }
    if field.field_type == FieldType::Select {
        out.push_str(",\"options\":[");
        for (index, option) in field.options.into_iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            out.push_str("{\"value\":");
            json_string(out, &option.value);
            out.push_str(",\"label\":");
            json_string(out, &option.label);
            out.push('}');
            if out.len() > MAX_JSON_BYTES {
                return Err(Error::Limit);
            }
        }
        out.push(']');
    }
    out.push('}');
    Ok(())
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown", not(rentnerpdf_wasm)))]
fn json_rect(out: &mut String, rect: Rect) {
    use std::fmt::Write as _;
    let _ = write!(
        out,
        ",\"x\":{},\"y\":{},\"width\":{},\"height\":{}",
        rect.x0,
        rect.y0,
        rect.width(),
        rect.height()
    );
}

fn json_string(out: &mut String, text: &str) {
    use std::fmt::Write as _;
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0'..='\u{1f}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}
