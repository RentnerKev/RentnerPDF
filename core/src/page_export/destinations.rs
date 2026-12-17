//! Links and actions inside the document. Every destination becomes an
//! explicit one, so the new file needs no names, and one that leads to a page
//! that stays behind disappears together with its action.

use crate::hash::{FxHashMap, FxHashSet};
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object};
use crate::pdf::writer::{Dict as WriteDict, Name, Obj, Ref};

use super::copy::{Copier, Result};

/// The document's named destinations.
pub(super) type Names = FxHashMap<Vec<u8>, MaybeRef<Object>>;

/// A place on an exported page.
pub(super) struct Destination {
    page: Ref,
    /// The whole source array; the view follows its first item.
    array: Array,
}

impl Copier<'_> {
    /// The destination `value` stands for, if its page is exported.
    pub(super) fn destination(&mut self, value: Option<Object>) -> Result<Option<Destination>> {
        let value = match value {
            Some(Object::Name(name) | Object::String(name)) => self.named(&name)?,
            value => value,
        };
        let value = match value {
            Some(Object::Dict(dict)) => self.entry(&dict, b"D")?,
            value => value,
        };
        let Some(Object::Array(array)) = value else {
            return Ok(None);
        };
        self.meter.charge_bytes(array.data().len(), 1)?;
        let id = match array.raw_iter().next() {
            Some(MaybeRef::Ref(id)) => Some(id),
            // Some writers count the pages, as links into other files do.
            Some(MaybeRef::NotRef(Object::Number(index)))
                if index.fract() == 0.0 && index >= 0.0 =>
            {
                let page = self.pdf.pages().get(index as usize);
                page.and_then(|page| page.raw().owner())
            }
            _ => None,
        };
        let page = id.and_then(|id| self.pages.get(&id).copied());
        Ok(page.map(|page| Destination { page, array }))
    }

    pub(super) fn write_destination(
        &mut self,
        destination: &Destination,
        output: Obj<'_>,
    ) -> Result<()> {
        let mut output = output.array();
        output.item(destination.page);
        for item in destination.array.raw_iter().skip(1) {
            self.write_value(item, output.push())?;
        }
        Ok(())
    }

    /// Whether an action still does what it is for. Other dictionaries do.
    pub(super) fn is_live_action(&mut self, dict: &Dict) -> Result<bool> {
        let Some(kind) = self.name_entry(dict, b"S")? else {
            return Ok(true);
        };
        match kind.as_slice() {
            b"GoTo" => {
                let target = self.entry(dict, b"D")?;
                Ok(self.destination(target)?.is_some())
            }
            // Article threads and document parts stay behind.
            b"Thread" | b"GoToDp" => Ok(false),
            // So do attachments. This action can also open another file.
            b"GoToE" => Ok(self.entry(dict, b"F")?.is_some()),
            // Without its fields, the action would apply to the whole form.
            b"ResetForm" | b"SubmitForm" => {
                let Some(fields) = self.array_entry(dict, b"Fields")? else {
                    return Ok(true);
                };
                // The first flag makes it a list of the fields to leave out.
                if let Some(Object::Number(flags)) = self.entry(dict, b"Flags")?
                    && flags as i64 & 1 == 1
                {
                    return Ok(true);
                }
                let mut fields = fields.raw_iter().peekable();
                Ok(fields.peek().is_none()
                    || fields.any(|field| match field {
                        MaybeRef::Ref(id) => self.fields.contains(&id),
                        MaybeRef::NotRef(field) => matches!(field, Object::String(_)),
                    }))
            }
            _ => Ok(true),
        }
    }

    /// Writes a `GoTo` action that [`Copier::is_live_action`] accepted.
    pub(super) fn write_go_to(&mut self, action: &Dict, output: &mut WriteDict) -> Result<()> {
        // `SD` leads into the tag tree.
        self.write_entries(action, output, |key| !matches!(key, b"D" | b"SD"))?;
        let target = self.entry(action, b"D")?;
        if let Some(destination) = self.destination(target)? {
            self.write_destination(&destination, output.insert(Name(b"D")))?;
        }
        Ok(())
    }

    fn named(&mut self, name: &[u8]) -> Result<Option<Object>> {
        let names = match self.names.take() {
            Some(names) => names,
            None => self.read_names()?,
        };
        let value = names.get(name).cloned();
        self.names = Some(names);
        match value {
            Some(value) => self.value(value),
            None => Ok(None),
        }
    }

    /// Reads all named destinations: the catalog's dictionary of PDF 1.1 and
    /// the name tree of later versions.
    fn read_names(&mut self) -> Result<Names> {
        let mut names = Names::default();
        let root = self.pdf.xref().root();
        let Some(catalog) = self.object(root)?.and_then(Object::into_dict) else {
            return Ok(names);
        };
        if let Some(dests) = self.dict_entry(&catalog, b"Dests")? {
            self.meter.charge_bytes(dests.data().len(), 1)?;
            names.extend(dests.entries().map(|(name, value)| (name.to_vec(), value)));
        }
        let tree = self.dict_entry(&catalog, b"Names")?;
        let mut nodes: Vec<_> = tree
            .and_then(|names| names.get_raw::<Object>(b"Dests"))
            .into_iter()
            .collect();
        let mut visited = FxHashSet::<ObjRef>::default();
        while let Some(node) = nodes.pop() {
            if let MaybeRef::Ref(id) = node
                && !visited.insert(id)
            {
                continue;
            }
            let Some(node) = self.value(node)?.and_then(Object::into_dict) else {
                continue;
            };
            self.meter.charge_bytes(node.data().len(), 1)?;
            if let Some(entries) = self.array_entry(&node, b"Names")? {
                let mut entries = entries.raw_iter();
                while let (Some(name), Some(value)) = (entries.next(), entries.next()) {
                    if let Some(Object::String(name)) = self.value(name)? {
                        names.entry(name).or_insert(value);
                    }
                }
            }
            if let Some(kids) = self.array_entry(&node, b"Kids")? {
                nodes.extend(kids.raw_iter());
            }
        }
        Ok(names)
    }
}
