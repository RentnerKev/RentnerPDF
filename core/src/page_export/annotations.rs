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

/// An annotation in the list of a page.
struct Listed {
    id: Option<ObjRef>,
    /// Its new number; `None` while it depends on others whether it stays.
    target: Option<Ref>,
    annotation: Annotation,
}

/// What a stamp keeps of the signature widget it replaces.
const STAMP_KEYS: &[&[u8]] = &[b"Rect", b"F", b"AP", b"AS", b"C", b"OC", b"M", b"NM"];

impl Copier<'_> {
    /// Decides which annotations of the pages stay. Returns the new numbers
    /// for every page, in its order.
    pub(super) fn select_annotations<'p>(
        &mut self,
        pages: impl Iterator<Item = (&'p Page, Ref)>,
    ) -> Result<Vec<Vec<Ref>>> {
        // A link can reset a field that only a later page shows, so all
        // fields are known before the first link is followed.
        let mut lists = Vec::new();
        for (source, page) in pages {
            lists.push(self.read_annotations(source, page)?);
        }
        let mut selected = Vec::with_capacity(lists.len());
        for list in lists {
            let mut targets = Vec::with_capacity(list.len());
            for listed in list {
                let Listed {
                    id,
                    target,
                    annotation,
                } = listed;
                let target = match target {
                    Some(target) => target,
                    None if self.leads_nowhere(&annotation.dict)? => continue,
                    None => {
                        let target = self.allocate();
                        if let Some(id) = id {
                            self.decide(id, Some(target));
                        }
                        target
                    }
                };
                self.push(target, Pending::Annotation(annotation));
                targets.push(target);
            }
            selected.push(targets);
        }
        Ok(selected)
    }

    /// Reads the annotations of a page and keeps the fields of its widgets.
    /// Files attached to the page stay behind like those of the document.
    fn read_annotations(&mut self, source: &Page, page: Ref) -> Result<Vec<Listed>> {
        let mut list = Vec::new();
        let Some(annotations) = self.array_entry(source.raw(), b"Annots")? else {
            return Ok(list);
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
            self.shared.charge_bytes(dict.data().len())?;
            let kind = self.name_entry(&dict, b"Subtype")?.unwrap_or_default();
            let target = match kind.as_slice() {
                b"FileAttachment" | b"Link" | b"Popup" => None,
                _ => Some(self.allocate()),
            };
            if let Some(id) = id {
                self.decide(id, target);
            }
            if kind == b"FileAttachment" {
                continue;
            }
            let signed = match target {
                Some(target) if kind == b"Widget" => self.select_field(&dict, id, target)?,
                _ => false,
            };
            list.push(Listed {
                id,
                target,
                annotation: Annotation { dict, page, signed },
            });
        }
        Ok(list)
    }

    /// Whether a link leads to a page that stays behind or that the file
    /// never had, or a popup belongs to an annotation that stays behind.
    fn leads_nowhere(&mut self, annotation: &Dict) -> Result<bool> {
        if self.is_named(annotation, b"Subtype", b"Popup")? {
            let parent = annotation.get_ref(b"Parent");
            return Ok(parent.is_some_and(|parent| self.known(parent).is_none()));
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
        target: Ref,
        output: &mut WriteDict,
    ) -> Result<()> {
        let Annotation { dict, page, signed } = annotation;
        output.pair(Name(b"P"), *page);
        if *signed {
            output.pair(Name(b"Type"), Name(b"Annot"));
            output.pair(Name(b"Subtype"), Name(b"Stamp"));
            return self.write_keys(dict, STAMP_KEYS, output);
        }
        let changed = self.changed_entries(dict, target)?;
        self.write_entries(dict, output, |key| {
            !(matches!(key, b"P" | b"Dest" | b"Kids") || belongs_to_source(key) || changed.has(key))
        })?;
        changed.write(output);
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
