//! The content of a letterhead page as krilla embeds it: hayro-write decodes
//! every stream of the page's `/Contents` (a stream listed twice is decoded
//! twice) and compresses the result again. The decoded bytes are measured
//! with the budget's decoders before that happens.

use hayro_syntax::Pdf;
use hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, Stream};

use super::decode::{self, Filter, Params, Refusal};
use super::meter::Meter;

/// Decoded bytes of the content of page `index` (counted twice: decoding
/// and compressing again), at most `cap`.
///
/// # Errors
///
/// [`Refusal::Budget`] beyond `cap`, [`Refusal::Predictor`] for stream
/// parameters that abort hayro-syntax.
pub(super) fn content_work(pdf: &Pdf, index: usize, cap: u64) -> Result<u64, Refusal> {
    let mut meter = Meter::new(cap);
    let Some(page) = pdf.pages().get(index) else {
        return Ok(0);
    };
    let contents = page.raw();
    let mut streams = Vec::new();
    if let Some(stream) = contents.get::<Stream<'_>>(b"Contents") {
        streams.push(stream);
    } else if let Some(array) = contents.get::<Array<'_>>(b"Contents") {
        for item in array.raw_iter() {
            let object = match item {
                MaybeRef::Ref(reference) => pdf.xref().get::<Object<'_>>(reference.into()),
                MaybeRef::NotRef(object) => Some(object),
            };
            if let Some(stream) = object.and_then(Object::into_stream) {
                streams.push(stream);
            }
        }
    }
    for stream in &streams {
        let before = meter.used();
        measure(stream, &mut meter)?;
        // Compressing again costs about as much as decoding.
        meter.charge(meter.used().saturating_sub(before))?;
    }
    Ok(meter.used())
}

/// Decodes one stream like `Stream::decoded_data`.
fn measure(stream: &Stream<'_>, meter: &mut Meter) -> Result<(), Refusal> {
    let dict = stream.dict();
    // A stream with an external file is not decoded.
    if matches!(
        dict.get::<Object<'_>>(b"F"),
        Some(Object::String(_) | Object::Dict(_))
    ) {
        return Ok(());
    }
    let chain = chain(dict);
    let raw = stream.raw_data();
    if decode::is_copy(&chain) {
        meter.charge_bytes(raw.len(), 1)?;
        return Ok(());
    }
    decode::measure(&raw, &chain, meter, None)?;
    Ok(())
}

/// The filters and parameters hayro-syntax reads from a stream dictionary.
fn chain(dict: &Dict<'_>) -> Vec<(Filter, Params)> {
    let name = dict
        .get::<Name<'_>>(b"F")
        .or_else(|| dict.get::<Name<'_>>(b"Filter"));
    if let Some(filter) = name.as_deref().and_then(Filter::from_name) {
        let params = dict
            .get::<Dict<'_>>(b"DP")
            .or_else(|| dict.get::<Dict<'_>>(b"DecodeParms"));
        return vec![(filter, params.as_ref().map(read_params).unwrap_or_default())];
    }
    let Some(filters) = dict
        .get::<Array<'_>>(b"F")
        .or_else(|| dict.get::<Array<'_>>(b"Filter"))
    else {
        return Vec::new();
    };
    let mut params = dict
        .get::<Array<'_>>(b"DP")
        .or_else(|| dict.get::<Array<'_>>(b"DecodeParms"))
        .map(|array| array.iter::<Object<'_>>());
    let mut chain = Vec::new();
    for filter in filters.iter::<Name<'_>>() {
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
    chain
}

fn read_params(dict: &Dict<'_>) -> Params {
    let defaults = Params::default();
    Params {
        predictor: dict.get::<u8>(b"Predictor").unwrap_or(defaults.predictor),
        colors: dict.get::<u8>(b"Colors").unwrap_or(defaults.colors),
        bits: dict
            .get::<u8>(b"BitsPerComponent")
            .unwrap_or(defaults.bits),
        columns: dict.get::<usize>(b"Columns").unwrap_or(defaults.columns),
        early_change: dict
            .get::<u8>(b"EarlyChange")
            .map_or(defaults.early_change, |value| value != 0),
    }
}
