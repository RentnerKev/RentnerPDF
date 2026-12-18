//! Layers (optional content). The default configuration decides what a page
//! shows and prints, so it comes along for the layers the pages use. Without
//! it, a hidden layer would become visible.

use crate::hash::FxHashSet;
use crate::pdf::syntax::Refusal;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object};
use crate::pdf::writer::{Array as WriteArray, Dict as WriteDict, Name, Obj, Ref};

use super::copy::{Copier, Result};

/// Configurations nest a few levels: lists of groups in their display order.
const MAX_LAYER_DEPTH: usize = 32;

/// The layers of a document that the new file uses.
struct Layers {
    used: Vec<Ref>,
    /// The default configuration of the source.
    configuration: Dict,
}

/// Lists of a configuration that can stand one after the other.
const LISTS: [&[u8]; 4] = [b"AS", b"Locked", b"Order", b"RBGroups"];

/// Writes the layer configuration after everything else, when the copied
/// layers are known.
pub(super) fn write_layers(
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    output: &mut WriteDict,
    current: &mut usize,
) -> Result<()> {
    let mut documents = Vec::new();
    for (position, (copier, catalog)) in copiers.iter_mut().zip(catalogs).enumerate() {
        *current = position;
        if let Some(layers) = copier.read_layers(catalog)? {
            documents.push((position, layers));
        }
    }
    if documents.is_empty() {
        return Ok(());
    }
    let mut output = output.insert(Name(b"OCProperties")).dict();
    let used = documents.iter().flat_map(|(_, layers)| &layers.used);
    output.insert(Name(b"OCGs")).array().items(used.copied());
    let mut output = output.insert(Name(b"D")).dict();
    if let [(position, layers)] = documents.as_slice() {
        *current = *position;
        return copiers[*position].write_configuration(&layers.configuration, &mut output, 0);
    }
    // One configuration cannot hide the layers of one document and show those
    // of another by default, so it lists all hidden ones.
    let mut hidden = Vec::new();
    for (position, layers) in &documents {
        *current = *position;
        hidden.extend(copiers[*position].hidden_layers(layers)?);
    }
    if !hidden.is_empty() {
        output.insert(Name(b"OFF")).array().items(hidden);
    }
    for key in LISTS {
        let mut lists = Vec::new();
        for (position, layers) in &documents {
            *current = *position;
            let list = copiers[*position].array_entry(&layers.configuration, key)?;
            lists.extend(list.map(|list| (*position, list)));
        }
        if lists.is_empty() {
            continue;
        }
        let mut output = output.insert(Name(key)).array();
        for (position, list) in lists {
            *current = position;
            copiers[position].write_layer_items(&list, &mut output, 0)?;
        }
    }
    Ok(())
}

impl Copier<'_> {
    fn read_layers(&mut self, catalog: &Dict) -> Result<Option<Layers>> {
        let Some(properties) = self.dict_entry(catalog, b"OCProperties")? else {
            return Ok(None);
        };
        let Some(layers) = self.array_entry(&properties, b"OCGs")? else {
            return Ok(None);
        };
        let used = self.known_layers(&layers);
        if used.is_empty() {
            return Ok(None);
        }
        let configuration = self.dict_entry(&properties, b"D")?.unwrap_or_default();
        Ok(Some(Layers {
            used,
            configuration,
        }))
    }

    /// The new numbers of those layers in a list that a page uses.
    fn known_layers(&self, layers: &Array) -> Vec<Ref> {
        let layers = layers.raw_iter().filter_map(|layer| match layer {
            MaybeRef::Ref(id) => self.known(id),
            MaybeRef::NotRef(_) => None,
        });
        layers.collect()
    }

    /// The layers that the configuration of their document hides.
    fn hidden_layers(&mut self, layers: &Layers) -> Result<Vec<Ref>> {
        let Layers {
            used,
            configuration,
        } = layers;
        let inverted = self.is_named(configuration, b"BaseState", b"OFF")?;
        let key: &[u8] = if inverted { b"ON" } else { b"OFF" };
        let listed = self.array_entry(configuration, key)?;
        let listed: FxHashSet<Ref> = listed
            .map(|layers| self.known_layers(&layers))
            .into_iter()
            .flatten()
            .collect();
        let used = used.iter().copied();
        Ok(used
            .filter(|layer| listed.contains(layer) != inverted)
            .collect())
    }

    fn write_configuration(
        &mut self,
        source: &Dict,
        output: &mut WriteDict,
        depth: usize,
    ) -> Result<()> {
        self.shared.charge_bytes(source.data().len())?;
        for (key, value) in source.entries() {
            if let Some(value) = self.layer_value(value)? {
                self.write_layer_value(value, output.insert(Name(key)), depth)?;
            }
        }
        Ok(())
    }

    fn write_layer_items(
        &mut self,
        list: &Array,
        output: &mut WriteArray,
        depth: usize,
    ) -> Result<()> {
        self.shared.charge_bytes(list.data().len())?;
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
                self.write_layer_items(&list, &mut output.array(), depth + 1)
            }
            MaybeRef::NotRef(Object::Dict(dict)) => {
                self.write_configuration(&dict, &mut output.dict(), depth + 1)
            }
            value => self.write_value(value, output),
        }
    }
}
