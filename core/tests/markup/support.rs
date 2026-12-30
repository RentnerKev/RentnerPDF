//! Helpers for the markup tests: decoding with the default limits, and a
//! serializer that writes an IR JSON document as the markup React renders
//! for the same components, optionally with the comments and blank text
//! React output contains.

use rentnerpdf::ir::Document;
use rentnerpdf::{Error, Limits};
use serde_json::{Map, Value};

pub fn decode(markup: &str) -> Result<Document, Error> {
    rentnerpdf::markup::to_document(markup.as_bytes(), &Limits::default())
}

pub fn error(markup: &str) -> Error {
    decode(markup).expect_err("invalid markup")
}

/// A document with one page around `content`.
pub fn page(content: &str) -> String {
    format!("<rpdf-document><rpdf-page>{content}</rpdf-page></rpdf-document>")
}

/// The IR JSON path's document.
pub fn json(json: &str) -> Document {
    Document::from_json(json.as_bytes()).expect("valid IR JSON")
}

/// Pseudo-random choices for markup noise (xorshift); `quiet()` makes none.
pub struct Noise(u64);

impl Noise {
    pub fn quiet() -> Self {
        Self(0)
    }

    pub fn seeded(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        if self.0 == 0 {
            return u64::MAX;
        }
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// True with probability 1/`one_in`; never when quiet.
    fn chance(&mut self, one_in: u64) -> bool {
        self.next().is_multiple_of(one_in) && self.0 != 0
    }

    /// Blank text or comments that React may put between boxes.
    fn between(&mut self, out: &mut String) {
        const NOISE: [&str; 7] = [
            " ",
            "\n    ",
            "<!-- -->",
            "<!--$-->",
            "<!--/$-->",
            "&nbsp;",
            "\u{3000}",
        ];
        while self.chance(3) {
            let index = usize::try_from(self.next() % 7).expect("small index");
            out.push_str(NOISE[index]);
        }
    }
}

/// Escapes text and attribute values like React's server renderer.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(character),
        }
    }
    out
}

fn kebab(key: &str) -> String {
    match key {
        "className" => "class".to_owned(),
        "style" => "style-json".to_owned(),
        _ => {
            let mut name = String::new();
            for character in key.chars() {
                if character.is_ascii_uppercase() {
                    name.push('-');
                    name.push(character.to_ascii_lowercase());
                } else {
                    name.push(character);
                }
            }
            name
        }
    }
}

fn attribute(out: &mut String, key: &str, value: &Value, noise: &mut Noise) {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) if noise.chance(2) => String::new(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    };
    out.push_str(&format!(" {}=\"{}\"", kebab(key), escape(&text)));
}

fn attributes(out: &mut String, object: &Map<String, Value>, skip: &[&str], noise: &mut Noise) {
    for (key, value) in object {
        if !skip.contains(&key.as_str()) {
            attribute(out, key, value, noise);
        }
    }
}

/// The markup of an IR JSON document (its `channel` stays out: it travels
/// next to the markup).
pub fn markup(document: &Value, noise: &mut Noise) -> String {
    let mut out = String::from("<rpdf-document");
    if let Some(Value::Object(meta)) = document.get("meta") {
        attributes(&mut out, meta, &[], noise);
    }
    for key in [
        "standards",
        "tagged",
        "attachments",
        "facturX",
        "formFields",
    ] {
        if let Some(value) = document.get(key) {
            attribute(&mut out, key, value, noise);
        }
    }
    out.push('>');
    for page in document["pages"].as_array().into_iter().flatten() {
        noise.between(&mut out);
        page_markup(&mut out, page, noise);
    }
    noise.between(&mut out);
    out.push_str("</rpdf-document>");
    out
}

const VARIANTS: [&str; 4] = ["first", "odd", "even", "last"];

fn page_markup(out: &mut String, page: &Value, noise: &mut Noise) {
    let Value::Object(object) = page else {
        panic!("a page is an object");
    };
    out.push_str("<rpdf-page");
    let mut skip = vec!["children", "notes", "header", "footer"];
    skip.extend(VARIANTS);
    attributes(out, object, &skip, noise);
    for variant in VARIANTS {
        if let Some(Value::Object(fields)) = object.get(variant) {
            let mut attribute_value = Map::new();
            if let Some(letterhead) = fields.get("letterhead") {
                attribute_value.insert("letterhead".to_owned(), letterhead.clone());
            }
            attribute(out, variant, &Value::Object(attribute_value), noise);
        }
    }
    out.push('>');
    let mut slots: Vec<(String, &Value)> = Vec::new();
    for region in ["header", "footer"] {
        if let Some(node) = object.get(region) {
            slots.push((region.to_owned(), node));
        }
    }
    for variant in VARIANTS {
        if let Some(Value::Object(fields)) = object.get(variant) {
            for region in ["header", "footer"] {
                if let Some(node) = fields.get(region) {
                    slots.push((format!("{variant}.{region}"), node));
                }
            }
        }
    }
    let children: Vec<&Value> = object
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    // React's Page component writes the slots before the children; a
    // noisy run puts them after.
    let slots_first = !noise.chance(2);
    if !slots_first {
        content_markup(out, object, &children, noise);
    }
    for (name, node) in slots {
        noise.between(out);
        out.push_str(&format!("<rpdf-slot name=\"{name}\">"));
        if !node.is_null() {
            node_markup(out, node, noise);
        }
        out.push_str("</rpdf-slot>");
    }
    if slots_first {
        content_markup(out, object, &children, noise);
    }
    noise.between(out);
    out.push_str("</rpdf-page>");
}

fn nodes(out: &mut String, nodes: &[&Value], noise: &mut Noise) {
    for node in nodes {
        noise.between(out);
        node_markup(out, node, noise);
    }
    noise.between(out);
}

/// The children of a box and its notes, which can also be between them.
fn content_markup(
    out: &mut String,
    object: &Map<String, Value>,
    children: &[&Value],
    noise: &mut Noise,
) {
    let notes = object.get("notes").and_then(Value::as_array);
    let before = if noise.chance(2) { children.len() } else { 0 };
    nodes(out, &children[..before], noise);
    for note in notes.into_iter().flatten() {
        note_markup(out, note, noise);
        noise.between(out);
    }
    nodes(out, &children[before..], noise);
}

fn note_markup(out: &mut String, note: &Value, noise: &mut Noise) {
    let Value::Object(object) = note else {
        panic!("a note is an object");
    };
    out.push_str("<rpdf-note");
    attributes(out, object, &["t", "text"], noise);
    out.push('>');
    string_markup(out, object["text"].as_str().expect("a text"), noise);
    out.push_str("</rpdf-note>");
}

fn node_markup(out: &mut String, node: &Value, noise: &mut Noise) {
    let Value::Object(object) = node else {
        panic!("a node is an object");
    };
    let kind = object["t"].as_str().expect("node kind");
    let tag = format!("rpdf-{kind}");
    out.push_str(&format!("<{tag}"));
    let skip: &[&str] = match kind {
        "text" => &["t", "text"],
        _ => &["t", "children", "notes"],
    };
    attributes(out, object, skip, noise);
    out.push('>');
    let children: Vec<&Value> = object
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    match kind {
        "text" => text_markup(out, &object["text"], noise),
        "view" => content_markup(out, object, &children, noise),
        "table" => {
            for row in children {
                noise.between(out);
                row_markup(out, row, noise);
            }
        }
        _ => {}
    }
    out.push_str(&format!("</{tag}>"));
}

fn row_markup(out: &mut String, row: &Value, noise: &mut Noise) {
    let Value::Object(object) = row else {
        panic!("a row is an object");
    };
    out.push_str("<rpdf-row");
    attributes(out, object, &["t", "children"], noise);
    out.push('>');
    for cell in object
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        noise.between(out);
        cell_markup(out, cell, noise);
    }
    out.push_str("</rpdf-row>");
}

fn cell_markup(out: &mut String, cell: &Value, noise: &mut Noise) {
    let Value::Object(object) = cell else {
        panic!("a cell is an object");
    };
    out.push_str("<rpdf-cell");
    attributes(out, object, &["t", "children", "notes"], noise);
    out.push('>');
    let children: Vec<&Value> = object
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    // A cell with one bare text node is how `<Cell>text</Cell>` decodes.
    let bare_text = match children.as_slice() {
        [Value::Object(text)] if !object.contains_key("notes") => {
            text.len() == 2
                && text.get("t") == Some(&Value::from("text"))
                && !is_blank_text(&text["text"])
        }
        _ => false,
    };
    if bare_text {
        text_markup(out, &children[0]["text"], noise);
    } else {
        content_markup(out, object, &children, noise);
    }
    out.push_str("</rpdf-cell>");
}

/// Text that the cell rule would not turn into a text node.
fn is_blank_text(text: &Value) -> bool {
    match text {
        Value::String(text) => text
            .chars()
            .all(|character| character.is_whitespace() || character == '\u{feff}'),
        _ => false,
    }
}

fn text_markup(out: &mut String, text: &Value, noise: &mut Noise) {
    match text {
        Value::String(text) => string_markup(out, text, noise),
        Value::Array(parts) => {
            for part in parts {
                match part {
                    Value::String(text) => string_markup(out, text, noise),
                    Value::Object(span) if span.get("t") == Some(&Value::from("span")) => {
                        out.push_str("<rpdf-span");
                        attributes(out, span, &["t", "text"], noise);
                        out.push('>');
                        text_markup(out, &span["text"], noise);
                        out.push_str("</rpdf-span>");
                    }
                    Value::Object(note) if note.get("t") == Some(&Value::from("note")) => {
                        note_markup(out, part, noise);
                    }
                    Value::Object(field) => {
                        let kind = field["t"].as_str().expect("placeholder kind");
                        let tag = match kind {
                            "pageNumber" => "rpdf-page-number",
                            "pageReference" => "rpdf-page-reference",
                            "totalPages" => "rpdf-total-pages",
                            _ => "rpdf-marker",
                        };
                        out.push_str(&format!("<{tag}"));
                        attributes(out, field, &["t"], noise);
                        out.push_str(&format!("></{tag}>"));
                    }
                    _ => panic!("text parts are strings, inline spans, notes and placeholders"),
                }
            }
        }
        _ => panic!("text is a string or parts"),
    }
}

/// Escaped text, split by React's `<!-- -->` separators now and then.
fn string_markup(out: &mut String, text: &str, noise: &mut Noise) {
    let characters: Vec<char> = text.chars().collect();
    let mut start = 0;
    for index in 1..characters.len() {
        if noise.chance(4) {
            out.push_str(&escape(
                &characters[start..index].iter().collect::<String>(),
            ));
            out.push_str("<!-- -->");
            start = index;
        }
    }
    out.push_str(&escape(&characters[start..].iter().collect::<String>()));
}
