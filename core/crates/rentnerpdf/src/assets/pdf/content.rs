//! The content of a letterhead page as Krilla imports it. The importer decodes
//! every stream of the page's `/Contents` (a stream listed twice is decoded
//! twice) and compresses the result again. The decoded bytes are measured
//! with the budget's decoders before that happens.

use hayro_syntax::Pdf;
use hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, Stream};

use super::decode::{self, Filter, Params, Refusal};
use super::meter::Meter;
use super::model::ParseWork;

/// Decoded bytes of the content of page `index` (counted twice: decoding
/// and compressing again), at most `cap`.
///
/// # Errors
///
/// [`Refusal::Budget`] beyond `cap`, [`Refusal::Predictor`] for stream
/// parameters that abort hayro-syntax.
pub(super) fn content_work(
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
    let Some(contents) = page.get_raw::<Object<'_>>(b"Contents") else {
        return Ok(meter.used());
    };
    match resolve(pdf, contents, &mut meter, parse)? {
        Some(Object::Stream(stream)) => measure(&stream, &mut meter)?,
        Some(Object::Array(array)) => {
            meter.charge_bytes(array.data().len(), 1)?;
            for item in array.raw_iter() {
                if let Some(Object::Stream(stream)) = resolve(pdf, item, &mut meter, parse)? {
                    measure(&stream, &mut meter)?;
                }
            }
        }
        _ => {}
    }
    Ok(meter.used())
}

fn resolve<'a>(
    pdf: &'a Pdf,
    object: MaybeRef<Object<'a>>,
    meter: &mut Meter,
    parse: &ParseWork,
) -> Result<Option<Object<'a>>, Refusal> {
    match object {
        MaybeRef::Ref(reference) => {
            meter.charge(parse.lookup(reference.obj_number))?;
            Ok(pdf.xref().get::<Object<'_>>(reference.into()))
        }
        MaybeRef::NotRef(object) => Ok(Some(object)),
    }
}

/// Decodes one stream like `Stream::decoded_data`.
fn measure(stream: &Stream<'_>, meter: &mut Meter) -> Result<(), Refusal> {
    let dict = stream.dict();
    meter.charge_bytes(dict.data().len(), 1)?;
    // A stream with an external file is not decoded.
    if matches!(
        dict.get::<Object<'_>>(b"F"),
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
    decode::measure(&raw, &chain, meter, None)?;
    // Include a second charge for concatenating and recompressing the content.
    meter.charge(meter.used() - before)?;
    Ok(())
}

/// The filters and parameters hayro-syntax reads from a stream dictionary.
pub(super) fn chain(dict: &Dict<'_>, meter: &mut Meter) -> Result<Vec<(Filter, Params)>, Refusal> {
    let name = dict
        .get::<Name<'_>>(b"F")
        .or_else(|| dict.get::<Name<'_>>(b"Filter"));
    if let Some(filter) = name.as_deref().and_then(Filter::from_name) {
        let params = dict
            .get::<Dict<'_>>(b"DP")
            .or_else(|| dict.get::<Dict<'_>>(b"DecodeParms"));
        return Ok(vec![(
            filter,
            params.as_ref().map(read_params).unwrap_or_default(),
        )]);
    }
    let Some(filters) = dict
        .get::<Array<'_>>(b"F")
        .or_else(|| dict.get::<Array<'_>>(b"Filter"))
    else {
        return Ok(Vec::new());
    };
    let mut params = dict
        .get::<Array<'_>>(b"DP")
        .or_else(|| dict.get::<Array<'_>>(b"DecodeParms"))
        .map(|array| array.iter::<Object<'_>>());
    let mut chain = Vec::new();
    for filter in filters.iter::<Name<'_>>() {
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

fn read_params(dict: &Dict<'_>) -> Params {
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
