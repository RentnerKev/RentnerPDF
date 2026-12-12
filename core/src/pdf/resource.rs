//! Resource dictionaries.
//!
//! Every content stream collects the objects it uses into a [`ResourceDictionaryBuilder`],
//! which hands out names in first-use order: a letter for the kind of resource (`g`
//! graphics state, `c` colour space, `s` shading, `x` XObject, `p` pattern, `f` font) and
//! the index within that kind. A stream's [`ResourceDictionary`] is written as an indirect
//! `/Resources` object by `ResourceDictionary::write_to`.
//!
//! Fonts are registered with `ResourceKind::Font`.

use std::collections::HashMap;

use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::writer::types::ProcSet;
use crate::pdf::writer::writers::{Form, FormXObject, Page, TilingPattern, Type3Font};
use crate::pdf::writer::{Finish, Name, Ref};

/// A kind of resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResourceKind {
    ExtGState,
    ColorSpace,
    Shading,
    XObject,
    Pattern,
    Font,
}

impl ResourceKind {
    /// The order the kinds are written in.
    const ALL: [Self; 6] = [
        Self::ColorSpace,
        Self::ExtGState,
        Self::Pattern,
        Self::XObject,
        Self::Shading,
        Self::Font,
    ];

    fn prefix(self) -> &'static str {
        match self {
            Self::ExtGState => "g",
            Self::ColorSpace => "c",
            Self::Shading => "s",
            Self::XObject => "x",
            Self::Pattern => "p",
            Self::Font => "f",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Collects the resources of one content stream.
#[derive(Debug, Default)]
pub(crate) struct ResourceDictionaryBuilder {
    entries: [Vec<Ref>; 6],
    numbers: [HashMap<Ref, u32>; 6],
    prefix: &'static str,
}

impl ResourceDictionaryBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A builder whose names start with `prefix`, for resources that must not clash with the
    /// names of a content stream.
    pub(crate) fn new_with_prefix(prefix: &'static str) -> Self {
        Self {
            prefix,
            ..Self::default()
        }
    }

    /// Registers an object and returns its name in the dictionary.
    pub(crate) fn register(&mut self, kind: ResourceKind, object: Ref) -> String {
        let index = kind.index();
        let next = u32::try_from(self.entries[index].len()).unwrap_or(u32::MAX);
        let number = *self.numbers[index].entry(object).or_insert_with(|| {
            self.entries[index].push(object);
            next
        });
        format!("{}{}{number}", self.prefix, kind.prefix())
    }

    pub(crate) fn finish(self) -> ResourceDictionary {
        ResourceDictionary {
            entries: self.entries,
            prefix: self.prefix,
        }
    }
}

/// The finished resources of a content stream.
#[derive(Debug, Eq, PartialEq, Hash, Clone, Default)]
pub(crate) struct ResourceDictionary {
    entries: [Vec<Ref>; 6],
    prefix: &'static str,
}

/// An object with a `/Resources` entry.
pub(crate) trait ResourceParent {
    /// Writes an empty direct `/Resources` dictionary.
    fn write_empty_resources(&mut self);
    /// Refers to an indirect `/Resources` dictionary.
    fn write_resources_ref(&mut self, resources: Ref);
}

macro_rules! resource_parent {
    ($($writer:ident),+) => {$(
        impl ResourceParent for $writer<'_> {
            fn write_empty_resources(&mut self) {
                self.resources().finish();
            }

            fn write_resources_ref(&mut self, resources: Ref) {
                self.pair(Name(b"Resources"), resources);
            }
        }
    )+};
}

resource_parent!(Page, FormXObject, TilingPattern, Type3Font);

impl ResourceParent for Form<'_> {
    fn write_empty_resources(&mut self) {
        self.default_resources().finish();
    }

    fn write_resources_ref(&mut self, resources: Ref) {
        self.pair(Name(b"DR"), resources);
    }
}

impl ResourceDictionary {
    /// Writes the dictionary as an indirect object and points `parent` to it. Without
    /// entries and without `/ProcSet` (PDF 2.0) an empty direct dictionary is written, because
    /// `/Resources` is mandatory.
    pub(crate) fn write_to(&self, parent: &mut impl ResourceParent, ser: &mut Serializer) {
        let proc_sets = !ser.settings.pdf_version().deprecates_proc_sets();
        let has_entries = self.entries.iter().any(|list| !list.is_empty());
        if !proc_sets && !has_entries {
            parent.write_empty_resources();
            return;
        }
        let reference = ser.new_ref();
        let mut resources = ser
            .chunk(Section::ResourceDictionaries)
            .indirect(reference)
            .start::<crate::pdf::writer::writers::Resources>();
        if proc_sets {
            resources.proc_sets([
                ProcSet::Pdf,
                ProcSet::Text,
                ProcSet::ImageColor,
                ProcSet::ImageGrayscale,
            ]);
        }
        for kind in ResourceKind::ALL {
            let list = &self.entries[kind.index()];
            if list.is_empty() {
                continue;
            }
            let mut dict = match kind {
                ResourceKind::ColorSpace => resources.color_spaces(),
                ResourceKind::ExtGState => resources.ext_g_states(),
                ResourceKind::Pattern => resources.patterns(),
                ResourceKind::XObject => resources.x_objects(),
                ResourceKind::Shading => resources.shadings(),
                ResourceKind::Font => resources.fonts(),
            };
            for (index, object) in list.iter().enumerate() {
                let name = format!("{}{}{index}", self.prefix, kind.prefix());
                dict.pair(Name(name.as_bytes()), *object);
            }
            dict.finish();
        }
        resources.finish();
        parent.write_resources_ref(reference);
    }
}
