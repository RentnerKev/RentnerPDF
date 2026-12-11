//! Reads the structure tree back from a PDF written by the PDF writer, whose object
//! dictionaries are plain text: `/Type/StructElem` objects with `/S`, `/K`
//! and their attributes, as a compact outline for assertions.

use std::collections::HashMap;

/// One structure element: its type, the attributes tests look at and its
/// children.
struct Element {
    kind: String,
    attributes: Vec<String>,
    kids: Vec<Kid>,
}

enum Kid {
    Element(u32),
    /// Marked content on a page.
    Content,
    /// An annotation (OBJR).
    Annotation,
}

/// The structure tree as `Document{Lang=en}(H1{T=Title}(mc) P(mc) …)`:
/// elements with their attributes in braces and children in parentheses,
/// `mc` for marked content and `annot` for an annotation.
pub fn outline(pdf: &[u8]) -> String {
    let text = String::from_utf8_lossy(pdf);
    let elements = elements(&text);
    let Some(root) = root(&text) else {
        return String::new();
    };
    let mut out = String::new();
    for kid in root {
        write(&elements, kid, &mut out);
    }
    out.trim_end().to_owned()
}

/// Every element of `kind`, written like [`outline`].
pub fn all(pdf: &[u8], kind: &str) -> Vec<String> {
    let text = String::from_utf8_lossy(pdf);
    let elements = elements(&text);
    let mut ids: Vec<&u32> = elements
        .iter()
        .filter(|(_, element)| element.kind == kind)
        .map(|(id, _)| id)
        .collect();
    ids.sort();
    ids.into_iter()
        .map(|id| {
            let mut out = String::new();
            write(&elements, Kid::Element(*id), &mut out);
            out.trim_end().to_owned()
        })
        .collect()
}

/// Structure element dictionaries of the given role in object order.
pub fn dictionaries<'a>(text: &'a str, kind: &str) -> Vec<&'a str> {
    objects(text)
        .into_iter()
        .map(|(_, body)| body)
        .filter(|body| {
            body.starts_with("<</Type/StructElem")
                && name_after(body, "/S/").as_deref() == Some(kind)
        })
        .collect()
}

/// Resolves a named destination to its physical page index.
pub fn destination_page(text: &str, name: &str) -> Option<usize> {
    let (_, names) = text.split_once("/Dests<</Names[")?;
    let (_, destination) = names.split_once(&format!("({name})"))?;
    let (destination, _) = destination.split_once(" 0 R")?;
    let destination = destination.trim().parse::<u32>().ok()?;
    let (_, body) = objects(text)
        .into_iter()
        .find(|(id, _)| *id == destination)?;
    let (page, _) = body.trim_start().strip_prefix('[')?.split_once(" 0 R")?;
    let id = page.trim().parse::<u32>().ok()?;
    objects(text)
        .into_iter()
        .filter(|(_, body)| {
            body.strip_prefix("<</Type/Page")
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()))
        })
        .position(|(page, _)| page == id)
}

fn write(elements: &HashMap<u32, Element>, kid: Kid, out: &mut String) {
    match kid {
        Kid::Content => out.push_str("mc "),
        Kid::Annotation => out.push_str("annot "),
        Kid::Element(id) => {
            let Some(element) = elements.get(&id) else {
                out.push_str("? ");
                return;
            };
            out.push_str(&element.kind);
            if !element.attributes.is_empty() {
                out.push('{');
                out.push_str(&element.attributes.join(","));
                out.push('}');
            }
            if !element.kids.is_empty() {
                out.push('(');
                let mut inner = String::new();
                for kid in &element.kids {
                    let kid = match kid {
                        Kid::Element(id) => Kid::Element(*id),
                        Kid::Content => Kid::Content,
                        Kid::Annotation => Kid::Annotation,
                    };
                    write(elements, kid, &mut inner);
                }
                out.push_str(inner.trim_end());
                out.push(')');
            }
            out.push(' ');
        }
    }
}

/// The objects of the file: number and dictionary text.
fn objects(text: &str) -> Vec<(u32, &str)> {
    let mut objects = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(" 0 obj\n") {
        let number_start = rest[..start]
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |index| index + 1);
        let number = rest[number_start..start].parse().unwrap_or(0);
        let body = &rest[start + 7..];
        let end = body.find("\nendobj").unwrap_or(body.len());
        objects.push((number, &body[..end]));
        rest = &body[end..];
    }
    objects
}

fn elements(text: &str) -> HashMap<u32, Element> {
    objects(text)
        .into_iter()
        .filter(|(_, body)| body.starts_with("<</Type/StructElem"))
        .map(|(number, body)| (number, element(body)))
        .collect()
}

fn root(text: &str) -> Option<Vec<Kid>> {
    let (_, body) = objects(text)
        .into_iter()
        .find(|(_, body)| body.starts_with("<</Type/StructTreeRoot"))?;
    Some(kids(body))
}

fn element(body: &str) -> Element {
    let kind = name_after(body, "/S/").unwrap_or_default();
    let mut attributes = Vec::new();
    for key in ["T", "Alt", "Lang"] {
        if let Some(value) = string_after(body, &format!("/{key}(")) {
            attributes.push(format!("{key}={value}"));
        }
    }
    for key in ["Scope", "ListNumbering"] {
        if let Some(value) = name_after(body, &format!("/{key}/")) {
            attributes.push(format!("{key}={value}"));
        }
    }
    for key in ["RowSpan", "ColSpan"] {
        if let Some(value) = number_after(body, &format!("/{key} ")) {
            attributes.push(format!("{key}={value}"));
        }
    }
    Element {
        kind,
        attributes,
        kids: kids(body),
    }
}

fn name_after(body: &str, key: &str) -> Option<String> {
    let start = body.find(key)? + key.len();
    let rest = &body[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

fn number_after(body: &str, key: &str) -> Option<String> {
    let start = body.find(key)? + key.len();
    let rest = &body[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

/// A literal string's text (no escapes in the tests' strings).
fn string_after(body: &str, key: &str) -> Option<String> {
    let start = body.find(key)? + key.len();
    let rest = &body[start..];
    let end = rest.find(')')?;
    Some(rest[..end].to_owned())
}

/// The children in `/K`: a reference, an MCID, or an array of references,
/// MCIDs, marked-content references and object references.
fn kids(body: &str) -> Vec<Kid> {
    let Some(start) = body.find("/K") else {
        return Vec::new();
    };
    let rest = body[start + 2..].trim_start();
    let list = if let Some(array) = rest.strip_prefix('[') {
        let mut depth = 0;
        let mut end = array.len();
        for (index, c) in array.char_indices() {
            match c {
                '[' | '<' => depth += 1,
                '>' => depth -= 1,
                ']' if depth == 0 => {
                    end = index;
                    break;
                }
                ']' => depth -= 1,
                _ => {}
            }
        }
        &array[..end]
    } else {
        let end = rest.find('/').unwrap_or(rest.len());
        &rest[..end]
    };
    let mut kids = Vec::new();
    let mut tokens = tokens(list).into_iter().peekable();
    while let Some(token) = tokens.next() {
        if token.starts_with("<<") {
            if token.contains("/OBJR") {
                kids.push(Kid::Annotation);
            } else {
                kids.push(Kid::Content);
            }
        } else if let Ok(number) = token.parse::<u32>() {
            // `n 0 R` is a reference; a lone number is an MCID.
            let mut lookahead = tokens.clone();
            if lookahead.next().as_deref() == Some("0") && lookahead.next().as_deref() == Some("R")
            {
                tokens.next();
                tokens.next();
                kids.push(Kid::Element(number));
            } else {
                kids.push(Kid::Content);
            }
        }
    }
    kids
}

/// Numbers, `R` and whole dictionaries.
fn tokens(list: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = list.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        if c == '<' && list[index..].starts_with("<<") {
            let mut depth = 0;
            let mut end = list.len();
            let mut position = index;
            while position < list.len() {
                if list[position..].starts_with("<<") {
                    depth += 1;
                    position += 2;
                } else if list[position..].starts_with(">>") {
                    depth -= 1;
                    position += 2;
                    if depth == 0 {
                        end = position;
                        break;
                    }
                } else {
                    position += list[position..].chars().next().map_or(1, char::len_utf8);
                }
            }
            tokens.push(list[index..end].to_owned());
            while chars.peek().is_some_and(|(next, _)| *next < end) {
                chars.next();
            }
        } else if c.is_ascii_alphanumeric() {
            let mut end = index + 1;
            while let Some((next, n)) = chars.peek() {
                if n.is_ascii_alphanumeric() {
                    end = next + 1;
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(list[index..end].to_owned());
        }
    }
    tokens
}
