//! The content of a letterhead page as the page importer reads it. It decodes
//! every stream of the page's `/Contents` (a stream listed twice is decoded
//! twice) and compresses the result again. The decoded bytes are measured
//! with the budget's decoders before that happens.

use std::borrow::Cow;

use crate::pdf::writer::{Buf, Name, Primitive};

use super::Pdf;
use super::object::{Array, Dict, MaybeRef, Object, Stream};

use super::decode::{self, Filter, Params, Refusal};
use super::lexer::Span;
use super::meter::Meter;
use super::model::ParseWork;

/// Decoded bytes of the content of page `index` (counted twice: decoding
/// and compressing again), at most `cap`.
///
/// # Errors
///
/// [`Refusal::Budget`] beyond `cap`, [`Refusal::Predictor`] for stream
/// parameters that abort the interpreter's stream decoding.
pub fn content_work(
    pdf: &Pdf,
    index: usize,
    cap: u64,
    parse: &ParseWork,
    copy_resources: bool,
) -> Result<u64, Refusal> {
    let mut meter = Meter::new(cap);
    let Some(page) = pdf.pages().get(index) else {
        return Ok(0);
    };
    if copy_resources {
        super::embed::check_page(pdf, page, parse, &mut meter)?;
    }
    let page = page.raw();
    meter.charge_bytes(page.data().len(), 1)?;
    let Some(contents) = page.get_raw::<Object>(b"Contents") else {
        return Ok(meter.used());
    };
    match resolve(pdf, contents, &mut meter, parse)? {
        Some(Object::Stream(stream)) => measure(&stream, &mut meter, parse)?,
        Some(Object::Array(array)) => {
            meter.charge_bytes(array.data().len(), 1)?;
            for item in array.raw_iter() {
                if let Some(Object::Stream(stream)) = resolve(pdf, item, &mut meter, parse)? {
                    measure(&stream, &mut meter, parse)?;
                }
            }
        }
        _ => {}
    }
    Ok(meter.used())
}

fn resolve(
    pdf: &Pdf,
    object: MaybeRef<Object>,
    meter: &mut Meter,
    parse: &ParseWork,
) -> Result<Option<Object>, Refusal> {
    match object {
        MaybeRef::Ref(reference) => {
            meter.charge(parse.lookup(reference.obj_number))?;
            Ok(pdf.xref().get::<Object>(reference))
        }
        MaybeRef::NotRef(object) => Ok(Some(object)),
    }
}

/// Decodes a content stream after charging its expansion. `None` if its
/// filters or data cannot be read.
///
/// # Errors
///
/// The same as [`content_work`].
pub(crate) fn decode_content(
    stream: &Stream,
    meter: &mut Meter,
    parse: &ParseWork,
) -> Result<Option<Vec<u8>>, Refusal> {
    measure(stream, meter, parse)?;
    Ok(stream.decoded())
}

/// Every name a content stream may use. A name always starts with a slash, so
/// this also finds names behind inline image data that a lexer could lose.
/// Slashes in strings and image data add names the stream does not use.
pub(crate) fn content_names(data: &[u8]) -> impl Iterator<Item = Cow<'_, [u8]>> {
    let lex = Span::new(data, 0, u64::MAX);
    let mut at = 0;
    std::iter::from_fn(move || {
        at += data.get(at..)?.iter().position(|&byte| byte == b'/')?;
        let (name, end) = lex.name(at).ok()?;
        at = end;
        Some(name)
    })
}

/// `data` with other names where `replacement` has one.
pub(crate) fn replace_names<'r>(
    data: &[u8],
    replacement: impl Fn(&[u8]) -> Option<&'r [u8]>,
) -> Vec<u8> {
    let lex = Span::new(data, 0, u64::MAX);
    let mut output = Buf::default();
    let mut at = 0;
    while let Some(start) = data[at..].iter().position(|&byte| byte == b'/') {
        let start = at + start;
        let Ok((name, end)) = lex.name(start) else {
            break;
        };
        output.raw(&data[at..start]);
        match replacement(&name) {
            Some(name) => Name(name).write_to(&mut output),
            None => output.raw(&data[start..end]),
        }
        at = end;
    }
    output.raw(&data[at..]);
    output.into_vec()
}

/// Decodes one stream like `Stream::decoded_data`.
fn measure(stream: &Stream, meter: &mut Meter, parse: &ParseWork) -> Result<(), Refusal> {
    let dict = stream.dict();
    meter.charge_bytes(dict.data().len(), 1)?;
    charge_filters(dict, meter, parse)?;
    // A stream with an external file is not decoded.
    if matches!(
        dict.get::<Object>(b"F"),
        Some(Object::String(_) | Object::Dict(_))
    ) {
        return Ok(());
    }
    let chain = chain(dict, meter)?;
    let raw = stream.raw_data();
    if decode::is_copy(&chain) {
        meter.charge_bytes(raw.len(), 2)?;
        return Ok(());
    }
    let before = meter.used();
    decode::measure(raw, &chain, meter, None)?;
    // Include a second charge for concatenating and recompressing the content.
    meter.charge(meter.used() - before)?;
    Ok(())
}

/// Charges the lookups of indirect filters and parameters. Any number of
/// streams can name the same large object, and [`chain`] reads it every time.
///
/// # Errors
///
/// [`Refusal::Budget`] when the meter runs out.
pub(crate) fn charge_filters(
    dict: &Dict,
    meter: &mut Meter,
    parse: &ParseWork,
) -> Result<(), Refusal> {
    let mut charge = |value: MaybeRef<Object>| match value {
        MaybeRef::Ref(id) => meter.charge(parse.lookup(id.obj_number)),
        MaybeRef::NotRef(_) => Ok(()),
    };
    for key in [&b"F"[..], b"Filter", b"DP", b"DecodeParms"] {
        let Some(value) = dict.get_raw::<Object>(key) else {
            continue;
        };
        charge(value)?;
        let items = match dict.get::<Object>(key) {
            Some(Object::Array(items)) => {
                items.raw_iter().try_for_each(&mut charge)?;
                items.iter::<Object>().collect()
            }
            item => Vec::from_iter(item),
        };
        for params in items.into_iter().filter_map(Object::into_dict) {
            params.entries().try_for_each(|(_, value)| charge(value))?;
        }
    }
    Ok(())
}

/// The filters and parameters the interpreter reads from a stream dictionary.
pub(super) fn chain(dict: &Dict, meter: &mut Meter) -> Result<Vec<(Filter, Params)>, Refusal> {
    let name = dict
        .get::<Vec<u8>>(b"F")
        .or_else(|| dict.get::<Vec<u8>>(b"Filter"));
    if let Some(filter) = name.as_deref().and_then(Filter::from_name) {
        let params = dict
            .get::<Dict>(b"DP")
            .or_else(|| dict.get::<Dict>(b"DecodeParms"));
        return Ok(vec![(
            filter,
            params.as_ref().map(read_params).unwrap_or_default(),
        )]);
    }
    let Some(filters) = dict
        .get::<Array>(b"F")
        .or_else(|| dict.get::<Array>(b"Filter"))
    else {
        return Ok(Vec::new());
    };
    let mut params = dict
        .get::<Array>(b"DP")
        .or_else(|| dict.get::<Array>(b"DecodeParms"))
        .map(|array| array.iter::<Object>());
    let mut chain = Vec::new();
    for filter in filters.iter::<Vec<u8>>() {
        meter.charge(32)?;
        let params = params
            .as_mut()
            .and_then(Iterator::next)
            .and_then(Object::into_dict)
            .as_ref()
            .map(read_params)
            .unwrap_or_default();
        if let Some(filter) = Filter::from_name(&filter) {
            chain.push((filter, params));
        }
    }
    Ok(chain)
}

fn read_params(dict: &Dict) -> Params {
    let defaults = Params::default();
    Params {
        predictor: dict.get::<u8>(b"Predictor").unwrap_or(defaults.predictor),
        colors: dict.get::<u8>(b"Colors").unwrap_or(defaults.colors),
        bits: dict.get::<u8>(b"BitsPerComponent").unwrap_or(defaults.bits),
        columns: dict.get::<usize>(b"Columns").unwrap_or(defaults.columns),
        early_change: dict
            .get::<u8>(b"EarlyChange")
            .map_or(defaults.early_change, |value| value != 0),
    }
}
