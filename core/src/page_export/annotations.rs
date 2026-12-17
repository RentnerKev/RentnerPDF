//! The annotations of exported pages. Which of them stay is decided for all
//! pages before anything is written, because annotations refer to each other
//! across pages: the widgets of one field, for example.

use crate::pdf::syntax::Page;
use crate::pdf::syntax::object::{Dict, MaybeRef, ObjRef, Object};
use crate::pdf::writer::{Dict as WriteDict, Name, Ref};

use super::copy::{Copier, Pending, Result, belongs_to_source};

/// An annotation of an exported page.
pub(super) struct Annotation {
    dict: Dict,
    page: Ref,
    /// The widget of a signed signature field. A signature covers the bytes of
    /// the source file and cannot survive, so only its appearance is kept.
    signed: bool,
}

/// What a stamp keeps of the signature widget it replaces.
const STAMP_KEYS: &[&[u8]] = &[b"Rect", b"F", b"AP", b"AS", b"C", b"OC", b"M", b"NM"];

impl Copier<'_> {
    /// Decides which annotations of `source` stay and gives them their
    /// numbers in page order.
    pub(super) fn select_annotations(&mut self, source: &Page, page: Ref) -> Result<Vec<Ref>> {
        let mut selected = Vec::new();
        let Some(annotations) = self.array_entry(source.raw(), b"Annots")? else {
            return Ok(selected);
        };
        for value in annotations.raw_iter() {
            let id = match value {
                MaybeRef::Ref(id) => Some(id),
                MaybeRef::NotRef(_) => None,
            };
            // A damaged file can list an annotation twice, on two pages.
            if id.is_some_and(|id| self.is_decided(id)) {
                continue;
            }
            let Some(dict) = self.value(value)?.and_then(Object::into_dict) else {
                continue;
            };
            self.meter.charge_bytes(dict.data().len(), 1)?;
            let target = if self.leads_nowhere(&dict)? {
                None
            } else {
                Some(self.allocate())
            };
            if let Some(id) = id {
                self.decide(id, target);
            }
            let Some(target) = target else {
                continue;
            };
            let signed =
                dict.name_eq(b"Subtype", b"Widget") && self.select_field(&dict, id, target)?;
            let annotation = Annotation { dict, page, signed };
            self.push(target, Pending::Annotation(annotation));
            selected.push(target);
        }
        Ok(selected)
    }

    /// Whether a link leads to a page that stays behind or that the file
    /// never had.
    fn leads_nowhere(&mut self, annotation: &Dict) -> Result<bool> {
        if !annotation.name_eq(b"Subtype", b"Link") {
            return Ok(false);
        }
        if let Some(action) = self.dict_entry(annotation, b"A")? {
            return Ok(!self.is_live_action(&action)?);
        }
        match self.entry(annotation, b"Dest")? {
            Some(target) => Ok(self.destination(Some(target))?.is_none()),
            None => Ok(false),
        }
    }

    pub(super) fn write_annotation(
        &mut self,
        annotation: &Annotation,
        output: &mut WriteDict,
    ) -> Result<()> {
        let Annotation { dict, page, signed } = annotation;
        output.pair(Name(b"P"), *page);
        if *signed {
            output.pair(Name(b"Type"), Name(b"Annot"));
            output.pair(Name(b"Subtype"), Name(b"Stamp"));
            return self.write_keys(dict, STAMP_KEYS, output);
        }
        self.write_entries(dict, output, |key| {
            !(matches!(key, b"P" | b"Dest" | b"Kids") || belongs_to_source(key))
        })?;
        self.write_kids(dict, output)?;
        let target = self.entry(dict, b"Dest")?;
        if let Some(destination) = self.destination(target)? {
            self.write_destination(&destination, output.insert(Name(b"Dest")))?;
        }
        Ok(())
    }

    /// The annotation or field a reference names, if it is a dictionary.
    pub(super) fn referenced_dict(
        &mut self,
        dict: &Dict,
        key: &[u8],
    ) -> Result<Option<(ObjRef, Dict)>> {
        let Some(id) = dict.get_ref(key) else {
            return Ok(None);
        };
        let target = self.object(id)?.and_then(Object::into_dict);
        Ok(target.map(|dict| (id, dict)))
    }
}
