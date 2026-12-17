//! The resources a page or form uses. Many files share one dictionary among
//! all pages; copying it whole would carry the images and fonts of every other
//! page into the new file.

use crate::hash::FxHashSet;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, Object, Stream};
use crate::pdf::syntax::{Page, RESOURCE_CATEGORIES, content_names, resource_categories};
use crate::pdf::writer::{Dict as WriteDict, Name};

use super::copy::{Copier, Result};

/// The resources copied for one page or form.
pub(super) struct Resources {
    categories: [Dict; 7],
    /// Names its content can use; `None` if the content cannot be read, which
    /// keeps every resource.
    used: Option<FxHashSet<Vec<u8>>>,
}

impl Resources {
    fn uses(&self, category: &[u8], name: &[u8]) -> bool {
        // These replace the device color spaces without being named.
        let default = category == b"ColorSpace"
            && matches!(name, b"DefaultGray" | b"DefaultRGB" | b"DefaultCMYK");
        default || self.used.as_ref().is_none_or(|used| used.contains(name))
    }
}

/// The names found so far and what is left to read for more of them.
#[derive(Default)]
struct Used {
    names: FxHashSet<Vec<u8>>,
    unread: Vec<Vec<u8>>,
    contents: Vec<Stream>,
}

impl Used {
    fn add(&mut self, name: &[u8]) {
        if !self.names.contains(name) {
            self.names.insert(name.to_vec());
            self.unread.push(name.to_vec());
        }
    }

    /// A color space is a name or an array that can contain a base space.
    fn add_color_space(&mut self, space: Option<Object>) {
        match space {
            Some(Object::Name(name)) => self.add(&name),
            Some(Object::Array(space)) => {
                for item in space.raw_iter().take(3) {
                    if let MaybeRef::NotRef(Object::Name(name)) = item {
                        self.add(&name);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Copier<'_> {
    pub(super) fn page_resources(&mut self, page: &Page) -> Result<Resources> {
        let mut contents = Vec::new();
        match self.entry(page.raw(), b"Contents")? {
            Some(Object::Stream(stream)) => contents.push(stream),
            Some(Object::Array(array)) => {
                self.meter.charge_bytes(array.data().len(), 1)?;
                for item in array.raw_iter() {
                    if let Some(Object::Stream(stream)) = self.value(item)? {
                        contents.push(stream);
                    }
                }
            }
            _ => {}
        }
        let categories = page.resources().clone();
        let used = self.used_names(contents, &categories)?;
        Ok(Resources { categories, used })
    }

    /// The resources of a form or tiling pattern that shares their dictionary
    /// with other objects. `None` for other streams, and for a dictionary of
    /// its own, which is copied as it is.
    pub(super) fn form_resources(&mut self, stream: &Stream) -> Result<Option<Resources>> {
        let dict = stream.dict();
        let Some(value) = dict.get_raw::<Object>(b"Resources") else {
            return Ok(None);
        };
        let is_content = self.is_named(dict, b"Subtype", b"Form")?
            || matches!(self.entry(dict, b"PatternType")?, Some(Object::Number(1.0)));
        if !is_content {
            return Ok(None);
        }
        let shared = matches!(value, MaybeRef::Ref(_));
        let Some(resources) = self.value(value)?.and_then(Object::into_dict) else {
            return Ok(None);
        };
        self.meter.charge_bytes(resources.data().len(), 1)?;
        if !shared
            && RESOURCE_CATEGORIES
                .iter()
                .all(|category| resources.get_ref(category).is_none())
        {
            return Ok(None);
        }
        self.charge_lookups(&resources, &RESOURCE_CATEGORIES)?;
        let categories = resource_categories(&resources);
        let used = self.used_names(vec![stream.clone()], &categories)?;
        Ok(Some(Resources { categories, used }))
    }

    pub(super) fn write_resources(
        &mut self,
        resources: &Resources,
        output: &mut WriteDict,
    ) -> Result<()> {
        for (category, dict) in RESOURCE_CATEGORIES.into_iter().zip(&resources.categories) {
            if dict.keys().any(|name| resources.uses(category, name)) {
                let mut output = output.insert(Name(category)).dict();
                self.write_entries(dict, &mut output, |name| resources.uses(category, name))?;
            }
        }
        Ok(())
    }

    /// The names in `contents` and in everything they draw that looks its
    /// names up in the same dictionary.
    fn used_names(
        &mut self,
        contents: Vec<Stream>,
        categories: &[Dict; 7],
    ) -> Result<Option<FxHashSet<Vec<u8>>>> {
        let mut used = Used {
            contents,
            ..Used::default()
        };
        while let Some(stream) = used.contents.pop() {
            let Some(data) = self.decode(&stream)? else {
                return Ok(None);
            };
            for name in content_names(&data) {
                used.add(&name);
            }
            while let Some(name) = used.unread.pop() {
                self.read_resource(&name, categories, &mut used)?;
            }
        }
        Ok(Some(used.names))
    }

    /// Adds what the resources called `name` use themselves: content streams
    /// without resources of their own, and color spaces given by name.
    fn read_resource(
        &mut self,
        name: &[u8],
        [states, shadings, patterns, objects, spaces, fonts, _]: &[Dict; 7],
        used: &mut Used,
    ) -> Result<()> {
        let borrows = |dict: &Dict| dict.get_raw::<Object>(b"Resources").is_none();
        if let Some(Object::Stream(object)) = self.entry(objects, name)? {
            if !self.is_named(object.dict(), b"Subtype", b"Form")? {
                used.add_color_space(self.entry(object.dict(), b"ColorSpace")?);
            } else if borrows(object.dict()) {
                used.contents.push(object);
            }
        }
        let mut painted = vec![self.entry(shadings, name)?];
        let mut selected = vec![self.dict_entry(states, name)?];
        let mut written = vec![self.dict_entry(fonts, name)?];
        match self.entry(patterns, name)? {
            Some(Object::Stream(pattern)) if borrows(pattern.dict()) => {
                used.contents.push(pattern);
            }
            Some(Object::Dict(pattern)) => {
                painted.push(self.entry(&pattern, b"Shading")?);
                selected.push(self.dict_entry(&pattern, b"ExtGState")?);
            }
            _ => {}
        }
        for shading in painted.into_iter().flatten() {
            let space = match &shading {
                Object::Dict(shading) => self.entry(shading, b"ColorSpace")?,
                Object::Stream(shading) => self.entry(shading.dict(), b"ColorSpace")?,
                _ => None,
            };
            used.add_color_space(space);
        }
        used.add_color_space(self.entry(spaces, name)?);
        for state in selected.into_iter().flatten() {
            if let Some(mask) = self.dict_entry(&state, b"SMask")?
                && let Some(Object::Stream(group)) = self.entry(&mask, b"G")?
                && borrows(group.dict())
            {
                used.contents.push(group);
            }
            // A state can select a font that the resources do not name.
            if let Some(font) = self.array_entry(&state, b"Font")?
                && let Some(font) = font.raw_iter().next()
            {
                written.push(self.value(font)?.and_then(Object::into_dict));
            }
        }
        for font in written.into_iter().flatten() {
            if !self.is_named(&font, b"Subtype", b"Type3")? || !borrows(&font) {
                continue;
            }
            let Some(glyphs) = self.dict_entry(&font, b"CharProcs")? else {
                continue;
            };
            for (_, glyph) in glyphs.entries() {
                if let Some(Object::Stream(glyph)) = self.value(glyph)? {
                    used.contents.push(glyph);
                }
            }
        }
        Ok(())
    }

    /// Writes the content streams of a page. They keep their encoded bytes.
    pub(super) fn write_contents(&mut self, page: &Page, output: &mut WriteDict) -> Result<()> {
        match page.raw().get_raw::<Object>(b"Contents") {
            Some(MaybeRef::NotRef(Object::Array(streams))) => {
                self.write_list(&streams, output.insert(Name(b"Contents")))
            }
            // An array that is an object of its own may name missing streams.
            Some(MaybeRef::Ref(id)) => {
                let streams: Option<Array> = match self.object(id)? {
                    Some(Object::Array(streams)) => Some(streams),
                    _ => None,
                };
                match streams {
                    Some(streams) => self.write_list(&streams, output.insert(Name(b"Contents"))),
                    None => self.write_keys(page.raw(), &[b"Contents"], output),
                }
            }
            _ => Ok(()),
        }
    }
}
