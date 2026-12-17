use std::fmt::Write as _;

use crate::hash::FxHashSet;
use crate::pdf::syntax::decode_text;
use crate::pdf::syntax::object::{Dict, ObjRef, Object};

use super::links::Destinations;
use super::{Document, Error, LinkDestination, MAX_REGION_BYTES, json_string};

pub(in crate::viewer) const MAX_OUTLINE_NODES: usize = 8192;
const MAX_OUTLINE_DEPTH: usize = 48;
const MAX_OUTLINE_BYTES: usize = 1024 * 1024;

pub(in crate::viewer) struct OutlineNode {
    pub(in crate::viewer) title: String,
    pub(in crate::viewer) page: Option<usize>,
    pub(in crate::viewer) left: Option<f64>,
    pub(in crate::viewer) top: Option<f64>,
    pub(in crate::viewer) children: Vec<Self>,
}

impl Document {
    /// Return the document bookmarks as UTF-8 JSON.
    pub fn outline_json(&self) -> Result<Vec<u8>, Error> {
        let index = self.indexed.xref();
        let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
        let first = catalog
            .get::<Dict>(b"Outlines")
            .and_then(|root| root.get_ref(b"First"));
        let mut reader = Reader {
            document: self,
            destinations: Destinations::new(self),
            visited: FxHashSet::default(),
        };
        encode(reader.siblings(first, 0)?)
    }
}

struct Reader<'a> {
    document: &'a Document,
    destinations: Destinations<'a>,
    visited: FxHashSet<ObjRef>,
}

impl Reader<'_> {
    fn siblings(
        &mut self,
        mut next: Option<ObjRef>,
        depth: usize,
    ) -> Result<Vec<OutlineNode>, Error> {
        let mut result = Vec::new();
        while let Some(reference) = next {
            if !self.visited.insert(reference) {
                break;
            }
            if self.visited.len() > MAX_OUTLINE_NODES || depth >= MAX_OUTLINE_DEPTH {
                return Err(Error::Limit);
            }
            let Some(dict) = self.document.indexed.xref().get::<Dict>(reference) else {
                break;
            };
            self.destinations.charge(dict.data().len())?;
            next = dict.get_ref(b"Next");
            let title = match dict.get::<Object>(b"Title") {
                Some(Object::String(title)) => {
                    if title.len() > MAX_REGION_BYTES {
                        return Err(Error::Limit);
                    }
                    self.destinations.charge(title.len())?;
                    decode_text(&title)
                }
                _ => String::new(),
            };
            let (page, left, top) = match self.destinations.action(&dict, false)? {
                Some(LinkDestination::Page { index, left, top }) => (Some(index), left, top),
                _ => (None, None, None),
            };
            let children = self.siblings(dict.get_ref(b"First"), depth + 1)?;
            result.push(OutlineNode {
                title,
                page,
                left,
                top,
                children,
            });
        }
        Ok(result)
    }
}

pub(in crate::viewer) fn encode(nodes: Vec<OutlineNode>) -> Result<Vec<u8>, Error> {
    let mut json = String::with_capacity(nodes.len().saturating_mul(64).min(MAX_OUTLINE_BYTES));
    let mut remaining = MAX_OUTLINE_NODES;
    encode_entries(&mut json, nodes, 0, &mut remaining)?;
    if json.len() > MAX_OUTLINE_BYTES {
        return Err(Error::Limit);
    }
    Ok(json.into_bytes())
}

fn encode_entries(
    json: &mut String,
    nodes: Vec<OutlineNode>,
    depth: usize,
    remaining: &mut usize,
) -> Result<(), Error> {
    if depth >= MAX_OUTLINE_DEPTH && !nodes.is_empty() {
        return Err(Error::Limit);
    }
    json.push('[');
    for (index, node) in nodes.into_iter().enumerate() {
        *remaining = remaining.checked_sub(1).ok_or(Error::Limit)?;
        if node.title.len() > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        if index != 0 {
            json.push(',');
        }
        json.push_str("{\"title\":");
        json_string(json, &node.title);
        if let Some(page) = node.page {
            let _ = write!(json, ",\"page\":{page}");
            if let Some(left) = node.left.filter(|left| left.is_finite()) {
                let _ = write!(json, ",\"left\":{left}");
            }
            if let Some(top) = node.top.filter(|top| top.is_finite()) {
                let _ = write!(json, ",\"top\":{top}");
            }
        }
        json.push_str(",\"children\":");
        encode_entries(json, node.children, depth + 1, remaining)?;
        json.push('}');
        if json.len() > MAX_OUTLINE_BYTES {
            return Err(Error::Limit);
        }
    }
    json.push(']');
    Ok(())
}
