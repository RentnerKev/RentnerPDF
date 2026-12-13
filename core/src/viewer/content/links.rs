use crate::geometry::{Affine, Point, Rect};
use crate::interpreter::TransformExt;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object};

use super::{Collector, Document, Error, LinkDestination, uri};

const MAX_LINK_WORK: usize = 8 * 1024 * 1024;
const MAX_NAME_DEPTH: usize = 32;

pub(super) fn collect(
    document: &Document,
    index: usize,
    transform: Affine,
    size: (f64, f64),
    collector: &mut Collector,
) -> Result<(), Error> {
    let page = document
        .indexed
        .pages()
        .get(index)
        .ok_or(Error::PageNotFound)?;
    let Some(annotations) = page.raw().get::<Array>(b"Annots") else {
        return Ok(());
    };
    let mut resolver = Destinations::new(document);
    resolver.charge(annotations.data().len())?;
    for annotation in annotations.iter::<Dict>() {
        resolver.charge(annotation.data().len())?;
        if !is_link(&annotation) {
            continue;
        }
        let Some(rect) = annotation.get::<crate::pdf::syntax::Rect>(b"Rect") else {
            continue;
        };
        let rect = transform.transform_rect_bbox(Rect::new(rect.x0, rect.y0, rect.x1, rect.y1));
        if let Some(destination) = resolver.action(&annotation)? {
            collector.link(rect, destination, size)?;
        }
    }
    Ok(())
}

fn is_link(annotation: &Dict) -> bool {
    // Hidden and NoView are ignored by the interpreter as well.
    annotation.get::<Vec<u8>>(b"Subtype").as_deref() == Some(b"Link")
        && annotation.get::<i32>(b"F").unwrap_or(0) & ((1 << 1) | (1 << 5)) == 0
}

pub(super) struct Destinations<'a> {
    document: &'a Document,
    remaining: usize,
}

impl<'a> Destinations<'a> {
    pub(super) fn new(document: &'a Document) -> Self {
        Self {
            document,
            remaining: MAX_LINK_WORK,
        }
    }

    pub(super) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.max(1))
            .ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn action(&mut self, annotation: &Dict) -> Result<Option<LinkDestination>, Error> {
        if let Some(action) = annotation.get::<Dict>(b"A") {
            self.charge(action.data().len())?;
            return match action.get::<Vec<u8>>(b"S").as_deref() {
                Some(b"URI") => {
                    let Some(Object::String(href)) = action.get(b"URI") else {
                        return Ok(None);
                    };
                    self.charge(href.len())?;
                    let href = std::str::from_utf8(&href).map_or_else(
                        |_| decode_text(&href),
                        |uri| uri.trim_start_matches('\u{FEFF}').to_owned(),
                    );
                    Ok(uri(&href))
                }
                Some(b"GoTo") => self.destination(action.get(b"D")),
                _ => Ok(None),
            };
        }
        self.destination(annotation.get(b"Dest"))
    }

    fn destination(&mut self, value: Option<Object>) -> Result<Option<LinkDestination>, Error> {
        let value = match value {
            Some(Object::Name(name) | Object::String(name)) => self.named(&name)?,
            other => other,
        };
        let value = match value {
            Some(Object::Dict(dict)) => {
                self.charge(dict.data().len())?;
                dict.get(b"D")
            }
            other => other,
        };
        let Some(Object::Array(array)) = value else {
            return Ok(None);
        };
        self.charge(array.data().len())?;
        Ok(self.explicit(&array))
    }

    fn explicit(&self, array: &Array) -> Option<LinkDestination> {
        let mut entries = array.raw_iter();
        let MaybeRef::Ref(reference) = entries.next()? else {
            return None;
        };
        let index = *self
            .document
            .destination_pages
            .get_or_init(|| {
                self.document
                    .indexed
                    .pages()
                    .iter()
                    .enumerate()
                    .filter_map(|(index, page)| Some((page.raw().owner()?, index)))
                    .collect()
            })
            .get(&reference)?;
        let Object::Name(kind) = self.resolve(entries.next()?)? else {
            return None;
        };
        let coordinate =
            |value: Option<MaybeRef<Object>>| match value.and_then(|value| self.resolve(value)) {
                Some(Object::Number(value)) if value.is_finite() => Some(value),
                _ => None,
            };
        let page = self.document.pdf.page(index)?;
        let crop = page.intersected_crop_box();
        let (x, y) = match kind.as_slice() {
            b"XYZ" | b"FitR" => {
                let x = coordinate(entries.next());
                if kind == b"FitR" {
                    entries.nth(1);
                }
                (x, coordinate(entries.next()))
            }
            b"FitH" | b"FitBH" => (None, coordinate(entries.next())),
            b"FitV" | b"FitBV" => (coordinate(entries.next()), None),
            b"Fit" | b"FitB" => (None, None),
            _ => return None,
        };
        let transform = page.initial_transform(true).to_kurbo();
        let [_, b, _, d, ..] = transform.as_coeffs();
        // A 90° or 270° page measures its displayed top from the PDF x axis.
        let top = if (b != 0.0 && x.is_some()) || (d != 0.0 && y.is_some()) {
            let point = transform * Point::new(x.unwrap_or(crop.x0), y.unwrap_or(crop.y1));
            let height = f64::from(page.render_dimensions().1);
            (point.y.is_finite() && height.is_finite()).then(|| point.y.max(0.0).min(height))
        } else {
            None
        };
        Some(LinkDestination::Page { index, top })
    }

    fn resolve(&self, value: MaybeRef<Object>) -> Option<Object> {
        match value {
            MaybeRef::Ref(reference) => self.document.indexed.xref().get(reference),
            MaybeRef::NotRef(value) => Some(value),
        }
    }

    fn named(&mut self, name: &[u8]) -> Result<Option<Object>, Error> {
        self.charge(name.len())?;
        let index = self.document.indexed.xref();
        let Some(catalog) = index.get::<Dict>(index.root()) else {
            return Ok(None);
        };
        self.charge(catalog.data().len())?;
        if let Some(destinations) = catalog.get::<Dict>(b"Dests") {
            self.charge(destinations.data().len())?;
            if let Some(value) = destinations.get(name) {
                return Ok(Some(value));
            }
        }
        let Some(tree) = catalog
            .get::<Dict>(b"Names")
            .and_then(|names| names.get::<Dict>(b"Dests"))
        else {
            return Ok(None);
        };
        self.name_tree(&tree, name, 0)
    }

    fn name_tree(
        &mut self,
        node: &Dict,
        name: &[u8],
        depth: usize,
    ) -> Result<Option<Object>, Error> {
        if depth >= MAX_NAME_DEPTH {
            return Err(Error::Limit);
        }
        self.charge(node.data().len())?;
        if let Some(limits) = node.get::<Array>(b"Limits") {
            self.charge(limits.data().len())?;
            let mut limits = limits.iter::<Object>();
            if let (Some(Object::String(min)), Some(Object::String(max))) =
                (limits.next(), limits.next())
                && (name < min.as_slice() || name > max.as_slice())
            {
                return Ok(None);
            }
        }
        if let Some(names) = node.get::<Array>(b"Names") {
            self.charge(names.data().len())?;
            let mut names = names.raw_iter();
            while let (Some(key), Some(value)) = (names.next(), names.next()) {
                if let Some(Object::String(key)) = self.resolve(key) {
                    self.charge(key.len())?;
                    if key == name {
                        return Ok(self.resolve(value));
                    }
                }
            }
        }
        if let Some(children) = node.get::<Array>(b"Kids") {
            self.charge(children.data().len())?;
            for child in children.iter::<Dict>() {
                if let Some(value) = self.name_tree(&child, name, depth + 1)? {
                    return Ok(Some(value));
                }
            }
        }
        Ok(None)
    }
}

pub(super) fn decode_text(bytes: &[u8]) -> String {
    if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair));
        return char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect();
    }
    if let Some(utf8) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(utf8).into_owned();
    }
    const ACCENTS: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const PDF_PUNCTUATION: [char; 31] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž',
    ];
    bytes
        .iter()
        .map(|&byte| match byte {
            0x18..=0x1F => ACCENTS[usize::from(byte - 0x18)],
            0x80..=0x9E => PDF_PUNCTUATION[usize::from(byte - 0x80)],
            0xA0 => '€',
            _ => char::from(byte),
        })
        .collect()
}
