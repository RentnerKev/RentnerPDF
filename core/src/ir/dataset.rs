//! The `data-*` attributes of a node, for tools around the PDF.

use std::borrow::Cow;

use crate::decode::wire::{ReadError, ReadJson, Reader};

/// `data-*` attributes in the order of the document: names without the
/// `data-` prefix and their values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dataset(pub Vec<(String, String)>);

impl ReadJson for Dataset {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        reader.object(|reader| {
            let mut entries: Vec<(String, String)> = Vec::new();
            while let Some(name) = reader.next_field()?.map(Cow::into_owned) {
                if entries.iter().any(|(known, _)| *known == name) {
                    return Err(reader.duplicate_field(&name));
                }
                let value = reader
                    .read()
                    .map_err(|error: ReadError| error.field(&name))?;
                entries.push((name, value));
            }
            Ok(Self(entries))
        })
    }
}

#[cfg(feature = "typescript")]
impl crate::typescript::TypeScript for Dataset {
    fn reference() -> String {
        "Readonly<Record<string, string>>".to_owned()
    }
}
