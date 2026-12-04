//! The IR's internally tagged enums (`t` selects the kind) without serde's
//! buffering. `#[serde(tag = "t")]` reads a whole object, children
//! included, before it knows the kind, so an error anywhere below a node is
//! reported where the node ends. When `t` is the object's first key, as the
//! TypeScript encoder and the JSX runtime write it, the remaining fields are
//! read in place instead and an error keeps the position of the field that
//! failed; decoding turns that position into its IR path
//! (`pages[0].children[1].className`). An object with `t` further back is
//! buffered as before and reports its errors where it ends.
//!
//! Both ways read the fields with the same deserializer type, so the node
//! decoders exist once in the binary.

use std::fmt;
use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde_json::{Map, Value};

/// An enum whose JSON objects name their kind in `t`.
pub(super) trait Tagged: Sized {
    /// The kinds as written in `t`; unknown kinds are an error.
    type Kind: DeserializeOwned;

    /// What a value of the enum is, for type errors.
    const EXPECTING: &'static str;

    /// Reads the fields besides `t` of an object of `kind`.
    fn read<'de, D: Deserializer<'de>>(kind: Self::Kind, fields: D) -> Result<Self, D::Error>;
}

/// Deserializes `T` from an object with a `t` field.
pub(super) fn deserialize<'de, T: Tagged, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    deserializer.deserialize_map(TaggedVisitor(PhantomData))
}

struct TaggedVisitor<T>(PhantomData<T>);

impl<'de, T: Tagged> Visitor<'de> for TaggedVisitor<T> {
    type Value = T;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(T::EXPECTING)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<T, A::Error> {
        // The fields before `t`.
        let mut fields = Map::new();
        let mut kind = None;
        while let Some(key) = map.next_key::<Key>()? {
            match key {
                Key::Tag if kind.is_some() => return Err(de::Error::duplicate_field("t")),
                Key::Tag => {
                    let tag = map.next_value()?;
                    if fields.is_empty() {
                        return T::read(tag, MapAccessDeserializer::new(map));
                    }
                    kind = Some(tag);
                }
                Key::Field(name) => {
                    let value = map.next_value()?;
                    if fields.contains_key(&name) {
                        return Err(de::Error::custom(format_args!("duplicate field `{name}`")));
                    }
                    fields.insert(name, value);
                }
            }
        }
        let kind = kind.ok_or_else(|| de::Error::missing_field("t"))?;
        // Read before the object ends, so the error is reported at it.
        reread(kind, &fields).map_err(de::Error::custom)
    }
}

/// Reads the buffered fields of an object whose `t` came later. They are
/// written back as JSON text and read like the fields after a leading `t`,
/// so both ways share one copy of the node decoders in the binary; reading
/// the `Value`s themselves would compile every node decoder a second time.
/// An error keeps its message without its position in that text.
fn reread<T: Tagged>(kind: T::Kind, fields: &Map<String, Value>) -> Result<T, String> {
    let text = serde_json::to_vec(fields).map_err(|error| error.to_string())?;
    let mut deserializer = serde_json::Deserializer::from_slice(&text);
    (&mut deserializer)
        .deserialize_map(Fields::<T>(kind))
        .map_err(|error| message(&error))
}

/// Reads the fields of an object whose kind is known.
struct Fields<T: Tagged>(T::Kind);

impl<'de, T: Tagged> Visitor<'de> for Fields<T> {
    type Value = T;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(T::EXPECTING)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
        T::read(self.0, MapAccessDeserializer::new(map))
    }
}

/// The text of `error` without the position serde_json appends to it.
fn message(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let position = format!(" at line {} column {}", error.line(), error.column());
    match text.strip_suffix(&position) {
        Some(message) => message.to_owned(),
        None => text,
    }
}

/// An object key: `t`, read without allocating, or another field.
enum Key {
    Tag,
    Field(String),
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;

        impl Visitor<'_> for KeyVisitor {
            type Value = Key;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a field name")
            }

            fn visit_str<E: de::Error>(self, key: &str) -> Result<Key, E> {
                Ok(if key == "t" {
                    Key::Tag
                } else {
                    Key::Field(key.to_owned())
                })
            }

            fn visit_string<E: de::Error>(self, key: String) -> Result<Key, E> {
                Ok(if key == "t" {
                    Key::Tag
                } else {
                    Key::Field(key)
                })
            }
        }

        deserializer.deserialize_identifier(KeyVisitor)
    }
}
