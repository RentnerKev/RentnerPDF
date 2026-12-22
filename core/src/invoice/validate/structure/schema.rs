//! The form of the tables that scripts/generate-invoice-schemas.ts writes
//! from the XML schemas, and the names of their elements.

use std::ops::Range;

use super::words::{ALPHABET, CAPITALS, COUNTS, MAX_NAME, WORD_BITS, WORDS};

/// The lexical form that a value must have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Lexical {
    /// `xs:string`, `xs:normalizedString`, `xs:token` and `xs:anyURI`: any
    /// text.
    Text,
    Decimal,
    Date,
    DateTime,
    Time,
    Boolean,
    Base64,
    /// `xs:language`.
    Language,
    /// A token of one to three characters: the unit codes of CII measures.
    Code3,
}

/// What the elements of a type contain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Model {
    /// The elements of the particles in their order.
    Sequence,
    /// One element of the particles.
    Choice,
    /// One element of another namespace, whose content is not checked: the
    /// content of a UBL extension.
    Any,
    /// A value with the attributes.
    Simple(Lexical),
}

/// A type: the range of its particles or, for a value, of its attributes.
pub(super) struct Type {
    pub(super) model: Model,
    pub(super) len: u8,
    pub(super) start: u16,
}

/// An attribute of a value.
pub(super) struct Attribute {
    /// The index of the name in [`Schema::attribute_names`].
    pub(super) name: u8,
    pub(super) lexical: Lexical,
    pub(super) required: bool,
    /// One more than the index of the fixed value in [`Schema::fixed`], 0
    /// without one.
    pub(super) fixed: u8,
}

/// The elements from `first` up to the next group: their names have the
/// same namespace and number of words.
pub(super) struct Group {
    pub(super) first: u16,
    /// The index of the group's first word in [`Schema::names`].
    pub(super) words_start: u16,
    pub(super) words: u8,
    pub(super) namespace: u8,
}

/// The tables of one syntax.
pub(super) struct Schema {
    /// The prefix for messages and the URI of each namespace.
    pub(super) namespaces: &'static [(&'static str, &'static str)],
    pub(super) groups: &'static [Group],
    /// The words of the element names: indices of the shared words of
    /// [`WORD_BITS`] each.
    pub(super) names: &'static [u8],
    /// The index of the type of each element.
    pub(super) element_types: &'static [u8],
    /// The bits of the index of an element.
    pub(super) element_bits: u32,
    /// The elements of the types: the index of the element and two bits,
    /// required and unbounded.
    pub(super) particles: &'static [u8],
    pub(super) types: &'static [Type],
    pub(super) attributes: &'static [Attribute],
    pub(super) attribute_names: &'static [&'static str],
    pub(super) fixed: &'static [&'static str],
}

/// The particles of a sequence or choice.
#[derive(Clone, Copy)]
pub(super) struct Particles {
    start: usize,
    pub(super) len: usize,
}

/// An element of a type with its cardinality.
#[derive(Clone, Copy)]
pub(super) struct Particle {
    pub(super) element: u16,
    pub(super) required: bool,
    pub(super) unbounded: bool,
}

/// The names of the elements of a schema: the check compares them for each
/// element of the XML, and unpacking one takes far longer than comparing it.
pub(super) struct Names {
    /// The local names one after the other.
    text: Vec<u8>,
    /// The namespace tag of each element and the end of its name.
    elements: Vec<(u8, usize)>,
}

impl Names {
    /// Some(true) when the element has the name, Some(false) when only the
    /// local name is the same.
    pub(super) fn matches(&self, element: u16, namespace: Option<u8>, local: &str) -> Option<bool> {
        let element = usize::from(element);
        let &(tag, end) = self.elements.get(element)?;
        let start = element
            .checked_sub(1)
            .and_then(|before| self.elements.get(before))
            .map_or(0, |&(_, end)| end);
        (self.text.get(start..end)? == local.as_bytes()).then_some(namespace == Some(tag))
    }
}

/// The number of `width` bits at `index` of a little-endian bit stream that
/// has two bytes of padding.
fn unpack(stream: &[u8], index: usize, width: u32) -> u16 {
    let bit = index * width as usize;
    let Some(&[first, second, third]) = stream.get(bit / 8..bit / 8 + 3) else {
        return 0;
    };
    let bits = u32::from_le_bytes([first, second, third, 0]) >> (bit % 8);
    u16::try_from(bits & ((1 << width) - 1)).unwrap_or_default()
}

impl Schema {
    pub(super) fn particles(&self, ty: &Type) -> Particles {
        Particles {
            start: usize::from(ty.start),
            len: usize::from(ty.len),
        }
    }

    /// The particle at `index`, None beyond the particles.
    pub(super) fn particle(&self, particles: Particles, index: usize) -> Option<Particle> {
        if index >= particles.len {
            return None;
        }
        let bits = self.element_bits;
        let value = unpack(self.particles, particles.start + index, bits + 2);
        Some(Particle {
            element: value & ((1 << bits) - 1),
            required: value >> bits & 1 != 0,
            unbounded: value >> (bits + 1) != 0,
        })
    }

    /// The attributes of a value.
    pub(super) fn attributes(&self, ty: &Type) -> &'static [Attribute] {
        let start = usize::from(ty.start);
        self.attributes
            .get(start..start + usize::from(ty.len))
            .unwrap_or_default()
    }

    /// The type of an element.
    pub(super) fn type_of(&self, element: u16) -> Option<u8> {
        self.element_types.get(usize::from(element)).copied()
    }

    /// The tag of a namespace URI of the document, None for others.
    pub(super) fn namespace(&self, uri: Option<&str>) -> Option<u8> {
        let uri = uri?;
        let tag = self
            .namespaces
            .iter()
            .position(|(_, known)| *known == uri)?;
        u8::try_from(tag).ok()
    }

    /// The namespace tag of an element and its local name, written into
    /// `buffer`.
    fn name<'b>(&self, element: u16, buffer: &'b mut [u8; MAX_NAME]) -> Option<(u8, &'b [u8])> {
        let group = self
            .groups
            .iter()
            .rev()
            .find(|group| group.first <= element)?;
        let words = usize::from(group.words);
        let start = usize::from(group.words_start) + usize::from(element - group.first) * words;
        let mut length = 0;
        for index in start..start + words {
            let word = unpack(self.names, index, WORD_BITS);
            let capitals = CAPITALS.contains(&word);
            for (position, symbol) in characters(word).enumerate() {
                let character = ALPHABET.get(usize::from(unpack(&WORDS, symbol, 5)))?;
                *buffer.get_mut(length)? = if position == 0 || capitals {
                    character.to_ascii_uppercase()
                } else {
                    *character
                };
                length += 1;
            }
        }
        Some((group.namespace, buffer.get(..length)?))
    }

    /// The names of all elements, unpacked.
    pub(super) fn names(&self) -> Names {
        let mut names = Names {
            text: Vec::new(),
            elements: Vec::with_capacity(self.element_types.len()),
        };
        let mut buffer = [0; MAX_NAME];
        for element in (0..).take(self.element_types.len()) {
            let (tag, name) = self.name(element, &mut buffer).unwrap_or_default();
            names.text.extend_from_slice(name);
            names.elements.push((tag, names.text.len()));
        }
        names
    }

    /// Appends the name of an element with the usual prefix, such as
    /// `cbc:ID`.
    fn write_name(&self, element: u16, out: &mut String) {
        let mut buffer = [0; MAX_NAME];
        let Some((tag, name)) = self.name(element, &mut buffer) else {
            return;
        };
        if let Some((prefix, _)) = self.namespaces.get(usize::from(tag)) {
            out.push_str(prefix);
            out.push(':');
        }
        out.push_str(str::from_utf8(name).unwrap_or_default());
    }

    /// The name of an element with the usual prefix.
    pub(super) fn qualified_name(&self, element: u16) -> String {
        let mut name = String::new();
        self.write_name(element, &mut name);
        name
    }

    /// The names of the particles' elements, joined by `or`.
    pub(super) fn alternatives(&self, particles: Particles) -> String {
        let mut names = String::new();
        for index in 0..particles.len {
            if let Some(particle) = self.particle(particles, index) {
                if index > 0 {
                    names.push_str(" or ");
                }
                self.write_name(particle.element, &mut names);
            }
        }
        names
    }
}

/// The range of the characters of a shared word; the words are grouped by
/// length.
fn characters(index: u16) -> Range<usize> {
    let mut index = usize::from(index);
    let mut offset = 0;
    for (length, &count) in (1..).zip(COUNTS.iter()) {
        let count = usize::from(count);
        if index < count {
            let start = offset + index * length;
            return start..start + length;
        }
        index -= count;
        offset += count * length;
    }
    0..0
}
