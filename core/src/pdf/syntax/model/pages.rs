//! Predicts the work for the lookups, the page tree and its resources.

use std::collections::{HashMap, HashSet};

use super::{At, LOOKUP_BYTES, Model, PAGE_BYTES, RECORD_BYTES, RESOURCE_KEYS, XREF_ENTRY_BYTES};
use crate::pdf::syntax::decode::Refusal;
use crate::pdf::syntax::lexer::{Item, Span, Value};

impl<'a> Model<'a> {
    /// The most a lookup of `number` reads: any definition with that
    /// number, and whatever its cross-reference offsets point at.
    pub(super) fn lookup_costs(&mut self) -> Result<HashMap<u32, u64>, Refusal> {
        self.meter.charge_bytes(
            self.defs.len().saturating_add(self.xref.len()),
            XREF_ENTRY_BYTES,
        )?;
        let mut costs = HashMap::new();
        for (&number, definitions) in &self.defs {
            let cost = definitions.iter().map(|def| def.cost).max().unwrap_or(0);
            costs.insert(number, cost.saturating_add(LOOKUP_BYTES));
        }
        for &(number, offset) in &self.xref {
            if let Some((_, cost)) = self.headers.get(&offset) {
                let entry = costs.entry(number).or_insert(LOOKUP_BYTES);
                *entry = (*entry).max(cost.saturating_add(LOOKUP_BYTES));
            }
        }
        Ok(costs)
    }

    /// Lookups of every entry and definition: the interpreter reads each one
    /// when the page tree cannot be read (the recovery in `page::read`) and
    /// while it copies the letterhead page's objects.
    pub(super) fn lookups(&mut self, costs: &HashMap<u32, u64>) -> Result<(), Refusal> {
        let mut total = 0_u64;
        for &(_, offset) in &self.xref {
            let cost = self
                .headers
                .get(&offset)
                .map_or(LOOKUP_BYTES, |(_, cost)| *cost);
            total = total.saturating_add(cost.saturating_mul(2));
        }
        // Object streams are decoded once; their members are parsed anew.
        for &(number, _, _) in &self.members {
            let cost = costs.get(&number).copied().unwrap_or(LOOKUP_BYTES);
            total = total.saturating_add(cost.saturating_mul(2));
        }
        for defs in self.defs.values() {
            for def in defs {
                total = total.saturating_add(def.cost.saturating_mul(2));
            }
        }
        self.meter.charge(total)?;
        Ok(())
    }

    /// Dictionaries a number can resolve to. The parser verifies the ID
    /// when it follows a cross-reference pointer.
    fn dict_bodies(&mut self, number: u32) -> Result<Vec<At>, Refusal> {
        let count = self.defs.get(&number).map_or(0, Vec::len);
        self.meter.charge_bytes(count, LOOKUP_BYTES)?;
        let mut bodies: Vec<At> = self
            .defs
            .get(&number)
            .map(|defs| defs.iter().map(|def| def.body).collect())
            .unwrap_or_default();
        bodies.retain(|body| self.is_dict_at(*body));
        bodies.sort_by_key(|body| (body.buffer, body.position));
        bodies.dedup();
        Ok(bodies)
    }

    /// The page tree: every node and page the interpreter can visit, each with
    /// its lookups, attributes and resources. Pages without resources of
    /// their own count with the largest resources any page-tree node has.
    pub(super) fn page_tree(&mut self, costs: &HashMap<u32, u64>) -> Result<(), Refusal> {
        // Nodes reached by number: page-tree roots and kids.
        let mut numbers: HashSet<u32> = HashSet::new();
        // Nodes given as direct dictionaries in `/Kids`.
        let mut direct: Vec<At> = Vec::new();
        let mut kids_lists: Vec<At> = Vec::new();
        let bodies: Vec<At> = self
            .defs
            .values()
            .flat_map(|defs| defs.iter().map(|def| def.body))
            .collect();
        for body in &bodies {
            if !self.is_dict_at(*body) {
                continue;
            }
            let slot = self.dict_slot(*body)?;
            if let Some(Value::Reference(root)) = self.slot_entry(slot, b"Pages")? {
                numbers.insert(root);
            }
            if self.slot_entry(slot, b"Kids")?.is_some() {
                kids_lists.push(*body);
            }
        }
        // Direct dictionaries in `/Kids` can hold `/Kids` themselves.
        let mut next = 0;
        while let Some(&node) = kids_lists.get(next) {
            next += 1;
            for (item, buffer) in self.kids(node)? {
                match item {
                    Item::Reference(number) => {
                        numbers.insert(number);
                    }
                    Item::Dict(position) => {
                        let at = At { buffer, position };
                        direct.push(at);
                        if self.entry(at, b"Kids")?.is_some() {
                            kids_lists.push(at);
                        }
                    }
                }
            }
        }
        // The resources a page without its own can inherit.
        let mut inherited = 0_u64;
        for node in kids_lists {
            inherited = inherited.max(self.resources(node, costs)?);
        }
        for number in numbers {
            let lookup = costs
                .get(&number)
                .copied()
                .unwrap_or(LOOKUP_BYTES)
                .saturating_mul(2);
            self.meter.charge(lookup)?;
            for body in self.dict_bodies(number)? {
                let node = self.node(body, costs, inherited)?;
                self.meter.charge(node)?;
            }
        }
        for at in direct {
            let node = self.node(at, costs, inherited)?;
            self.meter.charge(node)?;
        }
        // The recovery in `page::read`: every definition with `/Contents` is a page.
        for body in bodies {
            if self.is_dict_at(body) && self.entry(body, b"Contents")?.is_some() {
                let node = self.node(body, costs, 0)?;
                self.meter.charge(node)?;
            }
        }
        Ok(())
    }

    /// The items of a node's `/Kids`, direct or by reference.
    fn kids(&mut self, node: At) -> Result<Vec<(Item, usize)>, Refusal> {
        let Some((start, _)) = self.dict(node)?.get(b"Kids") else {
            return Ok(Vec::new());
        };
        let span = self.span(node);
        let mut arrays = Vec::new();
        if span.starts_with(start, b"[") {
            arrays.push(At {
                buffer: node.buffer,
                position: start,
            });
        } else if let Some((number, _)) = span.reference(start)? {
            for (value, body) in self.resolve(Value::Reference(number))? {
                if matches!(value, Value::Array(_)) {
                    arrays.push(body);
                }
            }
        }
        let mut items = Vec::new();
        for array in arrays {
            // A shared indirect /Kids array is read again for each parent.
            let span = self.span(array);
            let end = span.object(array.position)?.position();
            self.meter.charge_bytes(end - array.position, 1)?;
            let data = self.buffers.get(array.buffer).ok_or(Refusal::Budget)?;
            let span = Span::new(data, array.position, self.meter.left());
            let found = span.array_items(array.position, &mut self.meter, RECORD_BYTES)?;
            items.extend(found.into_iter().map(|item| (item, array.buffer)));
        }
        Ok(items)
    }

    /// One visit of a page-tree node: reading it, its attributes, and for a
    /// page its resources (or the inherited ones) and its list entry.
    fn node(&mut self, at: At, costs: &HashMap<u32, u64>, inherited: u64) -> Result<u64, Refusal> {
        let slot = self.dict_slot(at)?;
        let end = self
            .dicts
            .get(slot)
            .map_or(at.position, |dict| dict.outcome.position());
        let mut cost = u64::try_from(end - at.position)
            .unwrap_or(u64::MAX)
            .saturating_mul(2)
            .saturating_add(PAGE_BYTES);
        for key in [
            &b"MediaBox"[..],
            b"CropBox",
            b"Rotate",
            b"Resources",
            b"Kids",
            b"Type",
        ] {
            if let Some(Value::Reference(number)) = self.slot_entry(slot, key)? {
                cost = cost.saturating_add(costs.get(&number).copied().unwrap_or(LOOKUP_BYTES));
            }
        }
        let pages = self.slot_entry(slot, b"Kids")?.is_some();
        let own = self.resources(at, costs)?;
        let has_own = self.slot_entry(slot, b"Resources")?.is_some();
        cost = cost.saturating_add(if has_own || pages { own } else { inherited });
        Ok(cost)
    }

    /// What `Resources::new` reads for a page with the resources of the
    /// node at `at`: each of the seven categories, looked up anew.
    fn resources(&mut self, at: At, costs: &HashMap<u32, u64>) -> Result<u64, Refusal> {
        let Some(value) = self.entry(at, b"Resources")? else {
            return Ok(0);
        };
        let mut dicts = Vec::new();
        let mut cost = 0_u64;
        match value {
            Value::Dict(position) => {
                cost = self.entry_length(at, b"Resources")?;
                dicts.push(At {
                    buffer: at.buffer,
                    position,
                });
            }
            Value::Reference(number) => {
                cost = costs.get(&number).copied().unwrap_or(LOOKUP_BYTES);
                dicts = self.dict_bodies(number)?;
            }
            _ => {}
        }
        let mut categories = 0_u64;
        for dict in dicts {
            let mut sum = 0_u64;
            for key in RESOURCE_KEYS {
                sum = sum.saturating_add(match self.entry(dict, key)? {
                    Some(Value::Reference(number)) => {
                        costs.get(&number).copied().unwrap_or(LOOKUP_BYTES)
                    }
                    Some(_) => self.entry_length(dict, key)?,
                    None => 0,
                });
            }
            categories = categories.max(sum);
        }
        Ok(cost.saturating_add(categories))
    }
}
