//! Layers (optional content). The default configuration decides what a page
//! shows and prints, so it comes along for the layers the pages use. Without
//! it, a hidden layer would become visible.

use crate::pdf::syntax::Refusal;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object};
use crate::pdf::writer::{Dict as WriteDict, Name, Obj};

use super::copy::{Copier, Result};

/// Configurations nest a few levels: lists of groups in their display order.
const MAX_LAYER_DEPTH: usize = 32;

impl Copier<'_> {
    /// Writes the layer configuration after everything else, when the copied
    /// layers are known.
    pub(super) fn write_layers(&mut self, catalog: &Dict, output: &mut WriteDict) -> Result<()> {
        let Some(properties) = self.dict_entry(catalog, b"OCProperties")? else {
            return Ok(());
        };
        let Some(layers) = self.array_entry(&properties, b"OCGs")? else {
            return Ok(());
        };
        let used: Vec<_> = layers
            .raw_iter()
            .filter_map(|layer| match layer {
                MaybeRef::Ref(id) => self.known(id),
                MaybeRef::NotRef(_) => None,
            })
            .collect();
        if used.is_empty() {
            return Ok(());
        }
        let mut output = output.insert(Name(b"OCProperties")).dict();
        output.insert(Name(b"OCGs")).array().items(used);
        let mut configuration = output.insert(Name(b"D")).dict();
        if let Some(source) = self.dict_entry(&properties, b"D")? {
            self.write_configuration(&source, &mut configuration, 0)?;
        }
        Ok(())
    }

    fn write_configuration(
        &mut self,
        source: &Dict,
        output: &mut WriteDict,
        depth: usize,
    ) -> Result<()> {
        self.meter.charge_bytes(source.data().len(), 1)?;
        for (key, value) in source.entries() {
            if let Some(value) = self.layer_value(value)? {
                self.write_layer_value(value, output.insert(Name(key)), depth)?;
            }
        }
        Ok(())
    }

    fn write_layer_list(&mut self, list: &Array, output: Obj<'_>, depth: usize) -> Result<()> {
        self.meter.charge_bytes(list.data().len(), 1)?;
        let mut output = output.array();
        for item in list.raw_iter() {
            if let Some(value) = self.layer_value(item)? {
                self.write_layer_value(value, output.push(), depth)?;
            }
        }
        Ok(())
    }

    /// Reads a value of a configuration. A layer stays a reference; one that
    /// no page uses is left out.
    fn layer_value(&mut self, value: MaybeRef<Object>) -> Result<Option<MaybeRef<Object>>> {
        let MaybeRef::Ref(id) = value else {
            return Ok(Some(value));
        };
        if self.known(id).is_some() {
            return Ok(Some(value));
        }
        Ok(match self.object(id)? {
            Some(Object::Dict(dict)) if self.is_named(&dict, b"Type", b"OCG")? => None,
            Some(value) => Some(MaybeRef::NotRef(value)),
            None => None,
        })
    }

    fn write_layer_value(
        &mut self,
        value: MaybeRef<Object>,
        output: Obj<'_>,
        depth: usize,
    ) -> Result<()> {
        if depth >= MAX_LAYER_DEPTH {
            return Err(Refusal::Structure("more than 32 levels of layers").into());
        }
        match value {
            MaybeRef::NotRef(Object::Array(list)) => {
                self.write_layer_list(&list, output, depth + 1)
            }
            MaybeRef::NotRef(Object::Dict(dict)) => {
                self.write_configuration(&dict, &mut output.dict(), depth + 1)
            }
            value => self.write_value(value, output),
        }
    }
}
