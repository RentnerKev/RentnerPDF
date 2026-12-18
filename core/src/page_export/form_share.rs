//! One form out of the forms of several documents.
//!
//! Fields with the same name are one field to a reader and share their value.
//! A field of a later document therefore gets a new name if its own is taken,
//! and so do the fonts of the form. What applies to a whole form, such as the
//! button that clears it, goes on applying to the fields of its document.

use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use crate::hash::{FxHashMap, FxHashSet};
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object};
use crate::pdf::syntax::{RESOURCE_CATEGORIES, decode_text, replace_names};
use crate::pdf::writer::{Dict as WriteDict, Name, Obj, Ref, Str, TextStr};

use super::copy::{Copier, Result};

/// The flag of a form action that turns its fields into exceptions.
const EXCLUDE: i64 = 1;
/// The flag of a form action that sends the whole file.
const SUBMIT_PDF: i64 = 1 << 8;

/// The place of a document's fields in the form of the new file.
pub(super) struct FormShare {
    /// The top fields of all documents, and which of them are its own.
    roots: Rc<[Ref]>,
    own: Range<usize>,
    /// The names of its top fields. `Some` is a new name.
    names: FxHashMap<String, Option<String>>,
    /// `None` if no other document has a form.
    merged: Option<Merged>,
}

/// What a field takes along because the form of several documents has no
/// place for it.
struct Merged {
    /// The top fields of the document and their new names.
    roots: FxHashMap<Ref, Option<String>>,
    fonts: FxHashMap<Vec<u8>, Option<Vec<u8>>>,
    appearance: Option<Vec<u8>>,
    alignment: Option<i64>,
}

impl FormShare {
    pub(super) fn has_fields(&self) -> bool {
        !self.own.is_empty()
    }

    /// The new name of the field called `name`, with all its parents. `None`
    /// if the document has no such field.
    fn name(&self, name: &[u8]) -> Option<String> {
        let name = decode_text(name);
        let end = name.find('.').unwrap_or(name.len());
        let (top, rest) = name.split_at(end);
        Some(match self.names.get(top)? {
            Some(top) => format!("{top}{rest}"),
            None => name,
        })
    }
}

/// The names that all documents use for one kind of thing.
struct Taken<T> {
    /// Every name of every document: none of them is free.
    original: FxHashSet<T>,
    used: FxHashSet<T>,
    /// The last number of a name, so that merging a thousand copies of a form
    /// does not count up from the start for each.
    numbers: FxHashMap<T, u32>,
}

impl<T: Clone + Eq + Hash> Taken<T> {
    fn new(original: FxHashSet<T>) -> Self {
        Self {
            original,
            used: FxHashSet::default(),
            numbers: FxHashMap::default(),
        }
    }

    /// Places the names of one document. Those that an earlier one uses get
    /// a number.
    fn place(&mut self, names: &[T], numbered: impl Fn(&T, u32) -> T) -> FxHashMap<T, Option<T>> {
        let mut placed = FxHashMap::default();
        let mut used = Vec::new();
        for name in names {
            if placed.contains_key(name) {
                continue;
            }
            let mut new = None;
            if self.used.contains(name) {
                let number = self.numbers.entry(name.clone()).or_insert(1);
                let free = loop {
                    *number += 1;
                    let name = numbered(name, *number);
                    if !self.used.contains(&name) && !self.original.contains(&name) {
                        break name;
                    }
                };
                new = Some(free);
            }
            used.push(new.as_ref().unwrap_or(name).clone());
            placed.insert(name.clone(), new);
        }
        self.used.extend(used);
        placed
    }
}

/// Reads the forms of the retained fields and prepares them for one file.
pub(super) fn read_forms(
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    current: &mut usize,
) -> Result<Vec<Option<Dict>>> {
    let mut forms = Vec::with_capacity(copiers.len());
    for (position, (copier, catalog)) in copiers.iter_mut().zip(catalogs).enumerate() {
        *current = position;
        forms.push(match copier.roots.as_slice() {
            [] => None,
            _ => copier.dict_entry(catalog, b"AcroForm")?,
        });
    }
    if copiers.len() > 1 {
        share_forms(copiers, &forms, current)?;
    }
    Ok(forms)
}

fn share_forms(
    copiers: &mut [Copier<'_>],
    forms: &[Option<Dict>],
    current: &mut usize,
) -> Result<()> {
    let mut roots = Vec::new();
    let mut ranges = Vec::with_capacity(copiers.len());
    let mut names = Vec::with_capacity(copiers.len());
    let mut fonts = Vec::with_capacity(copiers.len());
    for (position, (copier, form)) in copiers.iter_mut().zip(forms).enumerate() {
        *current = position;
        let start = roots.len();
        let mut own_names: Vec<String> = Vec::new();
        let mut own_fonts: Vec<Vec<u8>> = Vec::new();
        if let Some(form) = form {
            roots.extend(copier.roots.iter().map(|root| root.target));
            let names = copier.roots.iter().filter_map(|root| root.name.as_deref());
            own_names.extend(names.map(decode_text));
            if let Some(resources) = copier.dict_entry(form, b"DR")?
                && let Some(fonts) = copier.dict_entry(&resources, b"Font")?
            {
                copier.shared.charge_bytes(fonts.data().len())?;
                own_fonts.extend(fonts.keys().map(<[u8]>::to_vec));
            }
        }
        ranges.push(start..roots.len());
        names.push(own_names);
        fonts.push(own_fonts);
    }
    if roots.is_empty() {
        return Ok(());
    }
    let roots: Rc<[Ref]> = roots.into();
    let several = forms.iter().flatten().count() > 1;
    let mut taken_names = Taken::new(names.iter().flatten().cloned().collect());
    let mut taken_fonts = Taken::new(fonts.iter().flatten().cloned().collect());
    for (position, (copier, form)) in copiers.iter_mut().zip(forms).enumerate() {
        *current = position;
        let names = taken_names.place(&names[position], |name, number| format!("{name}_{number}"));
        let merged = match form {
            Some(form) if several => {
                let fonts = taken_fonts.place(&fonts[position], |name, number| {
                    [name, format!("_{number}").as_bytes()].concat()
                });
                let new_name = |name: &Vec<u8>| names.get(&decode_text(name)).cloned().flatten();
                let own = copier.roots.iter();
                Some(Merged {
                    roots: own
                        .map(|root| (root.target, root.name.as_ref().and_then(new_name)))
                        .collect(),
                    fonts,
                    appearance: copier.string_entry(form, b"DA")?,
                    alignment: copier.integer_entry(form, b"Q")?,
                })
            }
            _ => None,
        };
        copier.form = Some(FormShare {
            roots: Rc::clone(&roots),
            own: ranges[position].clone(),
            names,
            merged,
        });
    }
    Ok(())
}

/// The entries of a field or annotation that differ in the new file.
#[derive(Default)]
pub(super) struct Changed {
    name: Option<String>,
    appearance: Option<Vec<u8>>,
    alignment: Option<i64>,
}

impl Changed {
    pub(super) fn has(&self, key: &[u8]) -> bool {
        match key {
            b"T" => self.name.is_some(),
            b"DA" => self.appearance.is_some(),
            b"Q" => self.alignment.is_some(),
            _ => false,
        }
    }

    pub(super) fn write(&self, output: &mut WriteDict) {
        if let Some(name) = &self.name {
            output.pair(Name(b"T"), TextStr(name));
        }
        if let Some(appearance) = &self.appearance {
            output.pair(Name(b"DA"), Str(appearance));
        }
        if let Some(alignment) = self.alignment {
            output.pair(Name(b"Q"), alignment);
        }
    }
}

impl Copier<'_> {
    /// Whether the new file has fields and several source documents.
    pub(super) fn shares_form(&self) -> bool {
        self.form.is_some()
    }

    fn merged(&self) -> Option<&Merged> {
        self.form.as_ref()?.merged.as_ref()
    }

    /// What a field or annotation needs as a part of several forms: a name
    /// and fonts that no other document uses, and the defaults of its form.
    pub(super) fn changed_entries(&mut self, dict: &Dict, target: Ref) -> Result<Changed> {
        let mut changed = Changed::default();
        if self.merged().is_none() {
            return Ok(changed);
        }
        let mut appearance = self.string_entry(dict, b"DA")?;
        let Some(merged) = self.merged() else {
            return Ok(changed);
        };
        if let Some(name) = merged.roots.get(&target) {
            changed.name.clone_from(name);
            appearance = appearance.or_else(|| merged.appearance.clone());
            if dict.get_raw::<Object>(b"Q").is_none() {
                changed.alignment = merged.alignment;
            }
        }
        let font = |name: &[u8]| merged.fonts.get(name)?.as_deref();
        changed.appearance = appearance.map(|appearance| replace_names(&appearance, font));
        Ok(changed)
    }

    /// Writes the default resources of several forms as one dictionary.
    pub(super) fn write_default_resources(
        copiers: &mut [Self],
        forms: &[(usize, &Dict)],
        output: &mut WriteDict,
    ) -> Result<()> {
        let mut sources = Vec::with_capacity(forms.len());
        for &(position, form) in forms {
            if let Some(resources) = copiers[position].dict_entry(form, b"DR")? {
                sources.push((position, resources));
            }
        }
        if sources.is_empty() {
            return Ok(());
        }
        let mut output = output.insert(Name(b"DR")).dict();
        for category in RESOURCE_CATEGORIES.into_iter().chain([&b"Encoding"[..]]) {
            let mut entries = Vec::new();
            for (position, resources) in &sources {
                let copier = &mut copiers[*position];
                if let Some(dict) = copier.dict_entry(resources, category)? {
                    copier.shared.charge_bytes(dict.data().len())?;
                    entries.push((*position, dict));
                }
            }
            if entries.is_empty() {
                continue;
            }
            let mut output = output.insert(Name(category)).dict();
            let mut written = FxHashSet::<Vec<u8>>::default();
            for (position, dict) in entries {
                let copier = &mut copiers[position];
                for (name, value) in dict.entries() {
                    // Appearances name their font only.
                    let fonts = copier.merged().filter(|_| category == b"Font");
                    let new = fonts.and_then(|merged| merged.fonts.get(name)?.clone());
                    let name = new.unwrap_or_else(|| name.to_vec());
                    if !written.contains(&name) {
                        copier.write_entry(&name, value, &mut output)?;
                        written.insert(name);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn action_flags(&mut self, action: &Dict) -> Result<i64> {
        Ok(self.integer_entry(action, b"Flags")?.unwrap_or(0))
    }

    /// Whether a form action can name this field in the new file.
    pub(super) fn keeps_field(&self, field: &MaybeRef<Object>) -> bool {
        match field {
            MaybeRef::Ref(id) => self.fields.contains(id),
            MaybeRef::NotRef(Object::String(name)) => {
                let share = self.form.as_ref();
                share.is_none_or(|share| share.name(name).is_some())
            }
            MaybeRef::NotRef(_) => false,
        }
    }

    /// Whether an action on the form stays what it is next to the fields of
    /// other documents. One that sends the whole file does not.
    pub(super) fn is_form_action_kept(&self, flags: i64) -> bool {
        !self.shares_form() || flags & SUBMIT_PDF == 0
    }

    /// Writes an action that hides fields, which it can name.
    pub(super) fn write_hide_action(
        &mut self,
        action: &Dict,
        output: &mut WriteDict,
    ) -> Result<()> {
        self.write_entries(action, output, |key| key != b"T")?;
        match self.entry(action, b"T")? {
            Some(Object::Array(fields)) => {
                self.write_field_list(Some(&fields), &[], output.insert(Name(b"T")))
            }
            Some(Object::String(name)) => {
                let share = self.form.as_ref();
                if let Some(name) = share.and_then(|share| share.name(&name)) {
                    output.pair(Name(b"T"), TextStr(&name));
                }
                Ok(())
            }
            _ => self.write_keys(action, &[b"T"], output),
        }
    }

    /// Writes an action that clears or sends fields. Without a list, it means
    /// every field of its document, not every field of the new file.
    pub(super) fn write_form_action(
        &mut self,
        action: &Dict,
        output: &mut WriteDict,
    ) -> Result<()> {
        self.write_entries(action, output, |key| !matches!(key, b"Fields" | b"Flags"))?;
        let listed = self
            .array_entry(action, b"Fields")?
            .filter(|fields| fields.raw_iter().next().is_some());
        let mut flags = self.action_flags(action)?;
        let Some(share) = &self.form else {
            return Ok(());
        };
        let roots = Rc::clone(&share.roots);
        let Range { start, end } = share.own;
        let added = match listed {
            None => {
                flags &= !EXCLUDE;
                [&roots[start..end], &[]]
            }
            Some(_) if flags & EXCLUDE != 0 => [&roots[..start], &roots[end..]],
            Some(_) => [&[][..], &[]],
        };
        if flags != 0 {
            output.pair(Name(b"Flags"), flags);
        }
        self.write_field_list(listed.as_ref(), &added, output.insert(Name(b"Fields")))
    }

    /// Writes the retained fields of `listed`, then the `added` ones.
    fn write_field_list(
        &mut self,
        listed: Option<&Array>,
        added: &[&[Ref]],
        output: Obj<'_>,
    ) -> Result<()> {
        let mut output = output.array();
        for field in listed.into_iter().flat_map(Array::raw_iter) {
            match field {
                MaybeRef::Ref(id) => {
                    if let Some(target) = self.resolve(id)? {
                        output.item(target);
                    }
                }
                MaybeRef::NotRef(Object::String(name)) => {
                    let share = self.form.as_ref();
                    if let Some(name) = share.and_then(|share| share.name(&name)) {
                        output.item(TextStr(&name));
                    }
                }
                MaybeRef::NotRef(_) => {}
            }
        }
        for fields in added {
            // Many actions can repeat a long list.
            self.shared.charge_bytes(fields.len().saturating_mul(8))?;
            output.items(fields.iter().copied());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Taken;

    #[test]
    fn later_names_get_a_number_that_no_document_uses() {
        let documents = [
            vec!["name", "city"],
            vec!["name", "name_2", "note", "name"],
            vec!["name", "city"],
        ];
        let mut taken = Taken::new(
            documents
                .iter()
                .flatten()
                .map(|&name| name.to_owned())
                .collect(),
        );
        let placed = documents.map(|names| {
            let names: Vec<_> = names.into_iter().map(str::to_owned).collect();
            let placed = taken.place(&names, |name, number| format!("{name}_{number}"));
            names
                .iter()
                .map(|name| placed[name].clone().unwrap_or_else(|| name.clone()))
                .collect::<Vec<_>>()
        });
        assert_eq!(placed[0], ["name", "city"]);
        assert_eq!(placed[1], ["name_3", "name_2", "note", "name_3"]);
        assert_eq!(placed[2], ["name_4", "city_2"]);
    }
}
