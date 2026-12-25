//! Finds the objects of a file whose cross-reference is damaged.

use super::sections::check_encryption;
use super::{Directory, Entry, LoadPdfError};
use crate::pdf::syntax::lexer::{Span, is_white, starts_object_number};
use crate::pdf::syntax::object::{Bytes, Context, MaybeRef, Object, identifier, parse};

pub(super) fn repair(file: &Bytes) -> Result<Directory, LoadPdfError> {
    let data = file.data();
    let lex = Span::new(data, 0, u64::MAX);
    let mut pos = 0;
    let mut catalog = None;
    let mut dir = Directory::default();
    while let Some(&byte) = data.get(pos) {
        if byte == b'%' {
            pos = lex.trivia(pos).map_err(|_| LoadPdfError::Invalid)?;
            continue;
        }
        if data[pos..].starts_with(b"trailer")
            && let Some(MaybeRef::NotRef(Object::Dict(dict))) = file
                .tail(pos + 7)
                .and_then(|b| parse(b, &Context::default(), false))
        {
            check_encryption(&dict)?;
            dir.root = dict.get_ref(b"Root").or(dir.root);
            dir.info = dict.get_ref(b"Info").or(dir.info);
        }
        if starts_object_number(data, pos)
            && let Some((id, after)) = identifier(data, pos, b"obj")
        {
            dir.entries.insert(
                id.obj_number,
                Entry::File {
                    offset: pos,
                    generation: id.generation,
                },
            );
            let body = lex.trivia(after).map_err(|_| LoadPdfError::Invalid)?;
            pos = body;
            if let Some(obj) = file
                .tail(body)
                .and_then(|bytes| parse(bytes, &Context::default(), true))
            {
                match obj {
                    MaybeRef::NotRef(Object::Dict(dict)) => {
                        if dict.get::<Vec<u8>>(b"Type").as_deref() == Some(b"Catalog") {
                            catalog = Some(id);
                        }
                        pos += dict.data().len();
                    }
                    MaybeRef::NotRef(Object::Stream(stream)) => {
                        match stream.dict().get::<Vec<u8>>(b"Type").as_deref() {
                            Some(b"ObjStm") => {
                                dir.containers.insert(id);
                            }
                            Some(b"XRef") => {
                                check_encryption(stream.dict())?;
                                dir.root = stream.dict().get_ref(b"Root").or(dir.root);
                                dir.info = stream.dict().get_ref(b"Info").or(dir.info);
                            }
                            _ => {}
                        }
                        let end = stream.raw_end();
                        pos = end;
                        while data.get(pos).is_some_and(|b| is_white(*b)) {
                            pos += 1;
                        }
                        if data.get(pos..).is_some_and(|s| s.starts_with(b"endstream")) {
                            pos += 9;
                        }
                    }
                    _ => {
                        if let Ok(outcome) = lex.value(body) {
                            pos = outcome.position().max(body);
                        }
                    }
                }
            }
            continue;
        }
        pos += 1;
    }
    dir.root = dir.root.or(catalog);
    Ok(dir)
}
