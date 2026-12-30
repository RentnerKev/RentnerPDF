//! How a file asks a reader to open it: `PageLayout`, `PageMode` and
//! `OpenAction` of the catalog.

use crate::ir::{InitialLayout, InitialSidebar, InitialView, InitialZoom, ZoomFit};
use crate::pdf::syntax::object::{Array, Dict, Object};

use super::links::Destinations;
use super::{Document, LinkDestination};

impl Document {
    /// How the file asks a reader to open it. What is missing or cannot be
    /// read is `None`; the print dialog is left out.
    pub fn initial_view(&self) -> &InitialView {
        self.initial_view.get_or_init(|| {
            let index = self.indexed.xref();
            index
                .get::<Dict>(index.root())
                .map(|catalog| read(self, &catalog))
                .unwrap_or_default()
        })
    }
}

fn read(document: &Document, catalog: &Dict) -> InitialView {
    let name = |key: &[u8]| match catalog.get::<Object>(key) {
        Some(Object::Name(name)) => Some(name),
        _ => None,
    };
    let (layout, scroll) = match name(b"PageLayout").as_deref() {
        Some(b"SinglePage") => (Some(InitialLayout::Single), Some(false)),
        Some(b"OneColumn") => (Some(InitialLayout::Single), None),
        Some(b"TwoPageLeft") => (Some(InitialLayout::Spread), Some(false)),
        Some(b"TwoColumnLeft") => (Some(InitialLayout::Spread), None),
        Some(b"TwoPageRight") => (Some(InitialLayout::SpreadAfterCover), Some(false)),
        Some(b"TwoColumnRight") => (Some(InitialLayout::SpreadAfterCover), None),
        _ => (None, None),
    };
    let sidebar = match name(b"PageMode").as_deref() {
        Some(b"UseOutlines") => Some(InitialSidebar::Outline),
        Some(b"UseThumbs") => Some(InitialSidebar::Thumbnails),
        Some(b"UseAttachments") => Some(InitialSidebar::Attachments),
        Some(b"UseNone") => Some(InitialSidebar::None),
        _ => None,
    };
    let (page, zoom) = opening(document, catalog).unwrap_or_default();
    InitialView {
        page,
        zoom,
        layout,
        scroll,
        sidebar,
        print: None,
    }
}

/// The page, counted from 1, and the zoom of the action or destination that
/// opens the file. The print dialog of this package has the destination in
/// its next action.
fn opening(document: &Document, catalog: &Dict) -> Option<(Option<u32>, Option<InitialZoom>)> {
    let entry = catalog.get::<Object>(b"OpenAction")?;
    let mut target = match entry {
        Object::Dict(action) if action.name_eq(b"S", b"Named") => {
            action.get::<Dict>(b"Next")?.get::<Object>(b"D")?
        }
        Object::Dict(action) if action.name_eq(b"S", b"GoTo") => action.get::<Object>(b"D")?,
        destination => destination,
    };
    let mut destinations = Destinations::new(document);
    if let Object::Name(name) | Object::String(name) = &target {
        target = destinations.named(name).ok()??;
    }
    if let Object::Dict(named) = &target {
        target = named.get::<Object>(b"D")?;
    }
    let Object::Array(array) = target else {
        return None;
    };
    let Some(LinkDestination::Page { index, .. }) = destinations.explicit(&array) else {
        return None;
    };
    Some((u32::try_from(index + 1).ok(), zoom(&destinations, &array)))
}

fn zoom(destinations: &Destinations, array: &Array) -> Option<InitialZoom> {
    let mut entries = array.raw_iter().skip(1);
    let Object::Name(kind) = destinations.resolve(entries.next()?)? else {
        return None;
    };
    match kind.as_slice() {
        b"Fit" | b"FitB" => Some(InitialZoom::Fit(ZoomFit::Page)),
        b"FitH" | b"FitBH" => Some(InitialZoom::Fit(ZoomFit::PageWidth)),
        b"XYZ" => match destinations.resolve(entries.nth(2)?)? {
            // Zero keeps the zoom of the reader.
            Object::Number(factor) => {
                let factor = factor as f32;
                (factor.is_finite() && factor >= 0.0001).then_some(InitialZoom::Factor(factor))
            }
            _ => None,
        },
        _ => None,
    }
}
