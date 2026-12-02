//! Document fields that reach the PDF and its XMP metadata as strings:
//! metadata, standards, attachments with names, MIME types, descriptions
//! and dates, the Factur-X descriptor, links, ids, bookmarks, roles,
//! languages and alt text. Structured input keeps the JSON valid, so the
//! fuzzer spends its time on the values, not on JSON syntax. Validation
//! and writing must never panic or fail with an internal error.
#![no_main]

use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;
use serde_json::{Value, json};

#[path = "engine.rs"]
mod engine;

const STANDARDS: [&str; 6] = [
    "pdf-a-2b", "pdf-a-2u", "pdf-a-3b", "pdf-a-3u", "pdf-ua-1", "none",
];
const LEVELS: [&str; 6] = [
    "MINIMUM",
    "BASIC WL",
    "BASIC",
    "EN 16931",
    "EXTENDED",
    "XRECHNUNG",
];
const RELATIONSHIPS: [&str; 5] = ["Source", "Data", "Alternative", "Supplement", "Unspecified"];
const ROLES: [&str; 6] = ["h1", "h2", "p", "figure", "artifact", "table"];

/// A short string: mostly from a small alphabet of interesting
/// characters, sometimes arbitrary.
fn text(input: &mut Unstructured<'_>) -> Result<String> {
    if input.ratio(1, 3)? {
        return input.arbitrary();
    }
    const PIECES: [&str; 16] = [
        "de", "-", "DE", "a", "1", ".", "/", "\\", ":", "<", ">", "&", "\"", "\u{0}", "\u{202e}",
        "#",
    ];
    let count = input.int_in_range(0..=12)?;
    let mut text = String::new();
    for _ in 0..count {
        text.push_str(input.choose(&PIECES)?);
    }
    Ok(text)
}

fn maybe(input: &mut Unstructured<'_>) -> Result<Option<String>> {
    Ok(if input.arbitrary()? {
        Some(text(input)?)
    } else {
        None
    })
}

fn document(input: &mut Unstructured<'_>) -> Result<(Value, Vec<Vec<u8>>)> {
    let mut meta = json!({});
    for field in [
        "title",
        "author",
        "subject",
        "creator",
        "lang",
        "creationDate",
    ] {
        if let Some(value) = maybe(input)? {
            meta[field] = Value::String(value);
        }
    }
    if input.arbitrary()? {
        meta["creationDate"] = json!("2026-12-01T09:30:00+01:00");
    }
    if input.arbitrary()? {
        meta["keywords"] = json!([text(input)?, text(input)?]);
    }
    let mut attachments = Vec::new();
    let mut assets = Vec::new();
    for _ in 0..input.int_in_range(0..=3)? {
        let mut attachment = json!({ "asset": assets.len(), "name": text(input)? });
        if let Some(mime) = maybe(input)? {
            attachment["mimeType"] = Value::String(mime);
        }
        if let Some(description) = maybe(input)? {
            attachment["description"] = Value::String(description);
        }
        if let Some(date) = maybe(input)? {
            attachment["modificationDate"] = Value::String(date);
        }
        attachment["relationship"] = json!(input.choose(&RELATIONSHIPS)?);
        attachments.push(attachment);
        let length = input.int_in_range(0..=64)?;
        assets.push(input.bytes(length)?.to_vec());
    }
    let standard = *input.choose(&STANDARDS)?;
    let mut document = json!({
        "v": 1,
        "meta": meta,
        "attachments": attachments,
        "tagged": input.arbitrary::<bool>()?,
        "pages": [{
            "size": { "width": 300, "height": 300 },
            "children": [
                { "t": "text", "text": text(input)?, "role": input.choose(&ROLES)?, "id": text(input)?, "lang": text(input)? },
                { "t": "view", "href": text(input)?, "alt": text(input)?, "bookmark": { "title": text(input)?, "level": input.int_in_range(0..=7_u8)? }, "children": [
                    { "t": "text", "text": text(input)? }
                ] }
            ]
        }]
    });
    if standard != "none" {
        document["standards"] = json!([standard]);
    }
    if input.arbitrary()? {
        let mut factur_x = json!({ "conformanceLevel": input.choose(&LEVELS)? });
        if let Some(name) = maybe(input)? {
            factur_x["documentFileName"] = Value::String(name);
        }
        document["facturX"] = factur_x;
    }
    Ok((document, assets))
}

fuzz_target!(|data: &[u8]| {
    let Ok((document, assets)) = document(&mut Unstructured::new(data)) else {
        return;
    };
    let json = document.to_string();
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(assets),
    );
});
