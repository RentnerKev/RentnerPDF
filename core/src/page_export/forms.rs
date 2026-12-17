//! Form fields. A field stays if one of its widgets is on an exported page,
//! with its value, its appearance and everything it inherits from its parents.

use crate::hash::FxHashSet;
use crate::pdf::syntax::object::{Dict, MaybeRef, ObjRef, Object};
use crate::pdf::writer::{Chunk, Dict as WriteDict, Name, Ref};

use super::copy::{Copier, Pending, Result, Root, Shared};

/// Deeper field trees are cut off, as in the viewer's form reader.
const MAX_FIELD_DEPTH: usize = 32;

impl Copier<'_> {
    /// Keeps the field of a widget and its parents. Returns whether it is a
    /// signed signature field, which is not kept.
    pub(super) fn select_field(
        &mut self,
        widget: &Dict,
        id: Option<ObjRef>,
        target: Ref,
    ) -> Result<bool> {
        let mut parents: Vec<(ObjRef, Dict)> = Vec::new();
        let mut kind = None;
        let mut value = None;
        let mut field = widget.clone();
        loop {
            kind = kind.or(self.entry(&field, b"FT")?);
            value = value.or(self
                .entry(&field, b"V")?
                .filter(|value| !matches!(value, Object::Null)));
            let Some((parent, dict)) = self.referenced_dict(&field, b"Parent")? else {
                break;
            };
            let known = id == Some(parent) || parents.iter().any(|(id, _)| *id == parent);
            if known || parents.len() >= MAX_FIELD_DEPTH {
                break;
            }
            self.shared.charge_bytes(dict.data().len())?;
            parents.push((parent, dict.clone()));
            field = dict;
        }
        let is_signature = matches!(&kind, Some(Object::Name(name)) if name == b"Sig");
        if is_signature && value.is_some() {
            return Ok(true);
        }
        self.fields.extend(id);
        let mut root = target;
        for (parent, dict) in parents {
            if self.is_decided(parent) {
                // Another widget brought this field and its parents along.
                return Ok(false);
            }
            root = self.allocate();
            self.decide(parent, Some(root));
            self.fields.insert(parent);
            self.push(root, Pending::Field(dict));
        }
        // The last one without a parent.
        let name = self.string_entry(&field, b"T")?;
        self.roots.push(Root { target: root, name });
        Ok(false)
    }

    pub(super) fn write_field(
        &mut self,
        field: &Dict,
        target: Ref,
        output: &mut WriteDict,
    ) -> Result<()> {
        let changed = self.changed_entries(field, target)?;
        self.write_entries(field, output, |key| key != b"Kids" && !changed.has(key))?;
        changed.write(output);
        self.write_kids(field, output)
    }

    /// Writes the retained fields and widgets below a field.
    pub(super) fn write_kids(&mut self, field: &Dict, output: &mut WriteDict) -> Result<()> {
        let kids = self.field_list(field, b"Kids")?;
        if !kids.is_empty() {
            output.insert(Name(b"Kids")).array().items(kids);
        }
        Ok(())
    }

    /// The new numbers of the retained fields in an array.
    fn field_list(&mut self, dict: &Dict, key: &[u8]) -> Result<Vec<Ref>> {
        let Some(list) = self.array_entry(dict, key)? else {
            return Ok(Vec::new());
        };
        Ok(list
            .raw_iter()
            .filter_map(|item| match item {
                MaybeRef::Ref(id) if self.fields.contains(&id) => self.known(id),
                _ => None,
            })
            .collect())
    }

    /// The top fields in the order of the source; those that the form does not
    /// list follow.
    fn top_fields(&mut self, form: &Dict) -> Result<Vec<Ref>> {
        let mut fields = self.field_list(form, b"Fields")?;
        let mut listed: FxHashSet<Ref> = fields.iter().copied().collect();
        for root in &self.roots {
            if listed.insert(root.target) {
                fields.push(root.target);
            }
        }
        Ok(fields)
    }
}

/// Writes the form of the retained fields. Signature flags and XFA data
/// describe the source document and stay behind.
pub(super) fn write_forms(
    copiers: &mut [Copier<'_>],
    forms: &[Option<Dict>],
    shared: &Shared<'_>,
    chunk: &mut Chunk,
    current: &mut usize,
) -> Result<Option<Ref>> {
    let forms: Vec<(usize, &Dict)> = forms
        .iter()
        .enumerate()
        .filter_map(|(position, form)| Some((position, form.as_ref()?)))
        .collect();
    if forms.is_empty() {
        return Ok(None);
    }
    let mut fields = Vec::new();
    let mut order = Vec::new();
    let mut needs_appearances = false;
    for &(position, form) in &forms {
        *current = position;
        let copier = &mut copiers[position];
        fields.extend(copier.top_fields(form)?);
        order.extend(copier.field_list(form, b"CO")?);
        let needed = copier.entry(form, b"NeedAppearances")?;
        needs_appearances |= matches!(needed, Some(Object::Boolean(true)));
    }
    let target = shared.allocate();
    let mut output = chunk.indirect(target).dict();
    output.insert(Name(b"Fields")).array().items(fields);
    if !order.is_empty() {
        output.insert(Name(b"CO")).array().items(order);
    }
    if needs_appearances {
        output.pair(Name(b"NeedAppearances"), true);
    }
    match forms.as_slice() {
        [(position, form)] => {
            copiers[*position].write_keys(form, &[b"DR", b"DA", b"Q"], &mut output)?;
        }
        // The other defaults went to the fields.
        forms => Copier::write_default_resources(copiers, forms, &mut output)?,
    }
    Ok(Some(target))
}
