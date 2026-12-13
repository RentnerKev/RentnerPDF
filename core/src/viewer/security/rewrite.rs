//! Write a private unencrypted PDF with the same live references and stream
//! filters. Compressed object-stream members are already decrypted as part of
//! their stream and retain their original xref slot.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use crate::pdf::syntax::{EncryptedIndex, IMPORT_MAX_NESTING};

use super::super::{Error, MAX_FILE_BYTES, UPPER_HEX, write_pdf_name};
use super::standard::{Cipher, ObjectCipher, Standard};

const MAX_OBJECTS: usize = 1 << 18;
const MAX_FILTERS: usize = 32;

pub(super) fn plaintext(input: EncryptedIndex, security: &Standard) -> Result<Vec<u8>, Error> {
    if input.index.len().saturating_add(input.members.len()) > MAX_OBJECTS {
        return Err(Error::Limit);
    }
    let header = if input.index.source().starts_with(b"%PDF-2.0") {
        b"%PDF-2.0\n%\xb5\xb5\xb5\xb5\n"
    } else {
        b"%PDF-1.7\n%\xb5\xb5\xb5\xb5\n"
    };
    let mut output = Output::with_capacity(input.index.source().len().min(MAX_FILE_BYTES))?;
    output.append(header)?;
    let mut xref = BTreeMap::<u32, [u8; 9]>::new();
    xref.insert(0, row(0, 0, 65535));
    let mut scratch = Vec::new();
    for id in input.index.ids_in_file_order() {
        if Some(id) == input.encryption_ref || id.obj_number == 0 {
            continue;
        }
        let object = input.index.get_raw(id).ok_or(Error::InvalidPdf)?;
        if let MaybeRef::NotRef(Object::Stream(stream)) = &object
            && stream.dict().name_eq(b"Type", b"XRef")
        {
            continue;
        }
        let generation = u16::try_from(id.generation).map_err(|_| Error::InvalidPdf)?;
        xref.insert(
            id.obj_number,
            row(1, output.offset()?, u32::from(generation)),
        );
        writeln!(&mut output, "{} {} obj", id.obj_number, generation)?;
        let mut writer = ObjectWriter {
            security,
            id,
            string_cipher: None,
            scratch: &mut scratch,
        };
        match object {
            MaybeRef::NotRef(Object::Stream(stream)) => writer.stream(&mut output, &stream)?,
            object => writer.value(&mut output, object, security.strings, 0)?,
        }
        output.append(b"\nendobj\n")?;
    }
    for (number, (container, slot)) in input.members {
        if number == 0 || container == 0 || !xref.get(&container).is_some_and(|entry| entry[0] == 1)
        {
            return Err(Error::InvalidPdf);
        }
        let slot = u32::try_from(slot).map_err(|_| Error::Limit)?;
        xref.insert(number, row(2, container, slot));
    }
    output.xref(&mut xref, input.index.root(), input.index.info())?;
    Ok(output.bytes)
}

fn row(kind: u8, first: u32, second: u32) -> [u8; 9] {
    let mut result = [kind; 9];
    result[1..5].copy_from_slice(&first.to_be_bytes());
    result[5..].copy_from_slice(&second.to_be_bytes());
    result
}

struct Output {
    bytes: Vec<u8>,
}

impl Output {
    fn with_capacity(capacity: usize) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        bytes.try_reserve(capacity).map_err(|_| Error::Limit)?;
        Ok(Self { bytes })
    }

    fn reserve(&mut self, added: usize) -> Result<(), Error> {
        if self.bytes.len().saturating_add(added) > MAX_FILE_BYTES {
            return Err(Error::Limit);
        }
        self.bytes.try_reserve(added).map_err(|_| Error::Limit)
    }

    fn append(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.reserve(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn offset(&self) -> Result<u32, Error> {
        u32::try_from(self.bytes.len()).map_err(|_| Error::Limit)
    }

    fn name(&mut self, value: &[u8]) -> Result<(), Error> {
        let needed = 1usize.saturating_add(value.len().saturating_mul(3));
        self.reserve(needed)?;
        write_pdf_name(&mut self.bytes, value);
        Ok(())
    }

    fn string(&mut self, value: &[u8]) -> Result<(), Error> {
        self.reserve(value.len().saturating_mul(2).saturating_add(2))?;
        self.bytes.push(b'<');
        for &byte in value {
            self.bytes.extend_from_slice(&[
                UPPER_HEX[usize::from(byte >> 4)],
                UPPER_HEX[usize::from(byte & 15)],
            ]);
        }
        self.bytes.push(b'>');
        Ok(())
    }

    fn xref(
        &mut self,
        rows: &mut BTreeMap<u32, [u8; 9]>,
        root: ObjRef,
        info: Option<ObjRef>,
    ) -> Result<(), Error> {
        let number = rows
            .last_key_value()
            .ok_or(Error::InvalidPdf)?
            .0
            .checked_add(1)
            .ok_or(Error::Limit)?;
        let size = number.checked_add(1).ok_or(Error::Limit)?;
        let offset = self.offset()?;
        rows.insert(number, row(1, offset, 0));
        write!(
            self,
            "{number} 0 obj\n<< /Type /XRef /Size {size} /Root {} {} R",
            root.obj_number, root.generation
        )?;
        if let Some(info) = info {
            write!(self, " /Info {} {} R", info.obj_number, info.generation)?;
        }
        self.append(b" /W [1 4 4] /Index [")?;
        let mut keys = rows.keys().copied().peekable();
        while let Some(first) = keys.next() {
            let mut last = first;
            while keys.peek() == last.checked_add(1).as_ref() && keys.next().is_some() {
                last += 1;
            }
            write!(self, "{first} {} ", last - first + 1)?;
        }
        let body_len = rows.len().checked_mul(9).ok_or(Error::Limit)?;
        write!(self, "] /Length {body_len} >>\nstream\n")?;
        self.reserve(body_len)?;
        for entry in rows.values() {
            self.bytes.extend_from_slice(entry);
        }
        write!(self, "\nendstream\nendobj\nstartxref\n{offset}\n%%EOF\n")?;
        Ok(())
    }
}

impl fmt::Write for Output {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        self.append(value.as_bytes()).map_err(|_| fmt::Error)
    }
}

impl From<fmt::Error> for Error {
    fn from(_: fmt::Error) -> Self {
        Self::Limit
    }
}

struct ObjectWriter<'a, 's> {
    security: &'a Standard,
    id: ObjRef,
    string_cipher: Option<ObjectCipher<'a>>,
    scratch: &'s mut Vec<u8>,
}

impl<'a> ObjectWriter<'a, '_> {
    fn cached_string_cipher(&mut self) -> Result<&ObjectCipher<'a>, Error> {
        if self.string_cipher.is_none() {
            self.string_cipher = Some(
                self.security
                    .object_cipher(self.security.strings, self.id)?,
            );
        }
        self.string_cipher.as_ref().ok_or(Error::InvalidPdf)
    }

    fn value(
        &mut self,
        output: &mut Output,
        value: MaybeRef<Object>,
        strings: Cipher,
        depth: usize,
    ) -> Result<(), Error> {
        if depth > IMPORT_MAX_NESTING {
            return Err(Error::Limit);
        }
        match value {
            MaybeRef::Ref(id) => write!(output, "{} {} R", id.obj_number, id.generation)?,
            MaybeRef::NotRef(object) => match object {
                Object::Null => output.append(b"null")?,
                Object::Boolean(value) => output.append(if value { b"true" } else { b"false" })?,
                Object::Number(number) => write!(output, "{number}")?,
                Object::Name(name) => output.name(&name)?,
                Object::String(value) => {
                    if strings == Cipher::Identity {
                        output.string(&value)?;
                    } else {
                        if self.string_cipher.is_none() {
                            self.string_cipher =
                                Some(self.security.object_cipher(strings, self.id)?);
                        }
                        if let Some(cipher) = &self.string_cipher {
                            cipher.decode_into(&value, self.scratch)?;
                        }
                        output.string(self.scratch)?;
                    }
                }
                Object::Array(array) => {
                    let mut iter = array.raw_iter();
                    self.array(output, &mut iter, strings, depth + 1)?;
                }
                Object::Dict(dict) => {
                    output.append(b"<<")?;
                    self.fields(output, &dict, &[], strings, depth + 1)?;
                    output.append(b" >>")?;
                }
                // A stream is legal only as the value of an indirect object.
                Object::Stream(_) => return Err(Error::InvalidPdf),
            },
        }
        Ok(())
    }

    fn array(
        &mut self,
        output: &mut Output,
        values: &mut dyn Iterator<Item = MaybeRef<Object>>,
        strings: Cipher,
        depth: usize,
    ) -> Result<(), Error> {
        output.append(b"[")?;
        for value in values {
            output.append(b" ")?;
            self.value(output, value, strings, depth)?;
        }
        output.append(b" ]")
    }

    fn fields(
        &mut self,
        output: &mut Output,
        dict: &Dict,
        omit: &[&[u8]],
        strings: Cipher,
        depth: usize,
    ) -> Result<(), Error> {
        let signature = dict.name_eq(b"Type", b"Sig") || dict.name_eq(b"Type", b"DocTimeStamp");
        for (key, value) in dict.raw_entries() {
            if omit.contains(&key) {
                continue;
            }
            let value = value.ok_or(Error::InvalidPdf)?;
            output.append(b" ")?;
            output.name(key)?;
            output.append(b" ")?;
            let method = if signature && key == b"Contents" {
                Cipher::Identity
            } else {
                strings
            };
            self.value(output, value, method, depth)?;
        }
        Ok(())
    }

    fn stream(&mut self, output: &mut Output, stream: &Stream) -> Result<(), Error> {
        let dict = stream.dict();
        let explicit = explicit_filter(dict)?;
        let external = matches!(
            dict.get::<Object>(b"F"),
            Some(Object::String(_) | Object::Dict(_))
        );
        let method = if external || (!self.security.metadata && dict.name_eq(b"Type", b"Metadata"))
        {
            Cipher::Identity
        } else if let Some(crypt) = explicit.as_ref() {
            self.security.named(&crypt.name)?
        } else if dict.name_eq(b"Type", b"EmbeddedFile") {
            self.security.embedded
        } else {
            self.security.streams
        };

        let mut custom_cipher = None;
        let plan = if method == self.security.strings {
            self.cached_string_cipher()?
                .plan_stream(stream.raw_data())?
        } else {
            let cipher = self.security.object_cipher(method, self.id)?;
            let plan = cipher.plan_stream(stream.raw_data())?;
            custom_cipher = Some(cipher);
            plan
        };

        output.append(b"<<")?;
        let omitted: &[&[u8]] = if explicit.is_some() {
            &[b"Length", b"Filter", b"DecodeParms"]
        } else {
            &[b"Length"]
        };
        self.fields(output, dict, omitted, self.security.strings, 0)?;
        if let Some(crypt) = explicit
            && !crypt.remaining.is_empty()
        {
            output.append(b" /Filter ")?;
            let mut remaining = crypt.remaining.into_iter();
            self.array(output, &mut remaining, self.security.strings, 1)?;
            if let Some(parameters) = crypt.remaining_parameters {
                let mut rest = parameters.raw_iter().skip(1).peekable();
                if rest.peek().is_some() {
                    output.append(b" /DecodeParms ")?;
                    self.array(output, &mut rest, self.security.strings, 1)?;
                }
            }
        }
        let plain_len = plan.plain_len();
        write!(output, " /Length {plain_len} >>\nstream\n")?;
        output.reserve(plain_len)?;
        if let Some(cipher) = &custom_cipher {
            cipher.write_stream(&plan, &mut output.bytes);
        } else if let Some(cipher) = &self.string_cipher {
            cipher.write_stream(&plan, &mut output.bytes);
        }
        output.append(b"\nendstream")
    }
}

struct ExplicitFilter {
    name: Vec<u8>,
    remaining: Vec<MaybeRef<Object>>,
    remaining_parameters: Option<Array>,
}

fn explicit_filter(dict: &Dict) -> Result<Option<ExplicitFilter>, Error> {
    let Some(filter) = dict.get::<Object>(b"Filter") else {
        return Ok(None);
    };
    let (remaining, parameters, remaining_parameters) = match filter {
        Object::Name(name) if name == b"Crypt" => {
            (Vec::new(), dict.get::<Dict>(b"DecodeParms"), None)
        }
        Object::Array(array) => {
            let mut names = array.iter::<Vec<u8>>();
            let Some(name) = names.next() else {
                return Ok(None);
            };
            if name != b"Crypt" {
                if names.take(MAX_FILTERS).any(|name| name == b"Crypt") {
                    return Err(Error::InvalidPdf);
                }
                return Ok(None);
            }
            let remaining: Vec<_> = array.raw_iter().skip(1).take(MAX_FILTERS).collect();
            if remaining.len() == MAX_FILTERS || names.any(|name| name == b"Crypt") {
                return Err(Error::InvalidPdf);
            }
            let params = dict.get::<Array>(b"DecodeParms");
            let first = params
                .as_ref()
                .and_then(|params| params.iter::<Object>().next())
                .and_then(Object::into_dict);
            (remaining, first, params)
        }
        _ => return Ok(None),
    };
    let name = parameters
        .and_then(|params| params.get::<Vec<u8>>(b"Name"))
        .unwrap_or_else(|| b"Identity".to_vec());
    Ok(Some(ExplicitFilter {
        name,
        remaining,
        remaining_parameters,
    }))
}
