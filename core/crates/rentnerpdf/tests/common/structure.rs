//! Descriptions of rendered PDFs for the PDF structure snapshots
//! (`tests/pdf_structure.rs`). hayro-syntax, the reader of the visual
//! suite, reads the file, so a description depends neither on the engine's
//! PDF reader nor on its writer. It follows the document information, the
//! catalog and every page, ending each page with its text as [`page_lines`]
//! extracts it, and leaves out what only the writer chooses:
//!
//! - Object numbers: an object reached more than once is labelled `@n` in
//!   the order it is first described; references to pages read `page n`.
//! - Resource names: the entries of a resource dictionary, also of the form
//!   defaults in `/DR`, are listed by their descriptions, without their names.
//! - Stream encoding: `/Length`, `/Filter`, `/DecodeParms` and `/DL` are left
//!   out, and data is described by its decoded length and FNV-1a hash. Content
//!   streams and CMaps are only named, because the visual suite and the
//!   extracted text check what they draw and map; XMP packets are written
//!   out with one element per line.
//! - Numbers are rounded to three decimals and font subset tags read `SUBSET`.
//! - File identifiers, which hash the written bytes, read `(file ID)` in the
//!   XMP packet, and the engine version in the producer reads `(version)`, so
//!   a release does not change the descriptions.
//!
//! Dictionary entries are sorted by key, after `/Type`, `/Subtype` and `/S`.
//! Back links (`/Parent`, `/P` references, `/Prev`, `/Next`, `/Last`) are not
//! followed: `/First` lists the whole chain of outline items. The structure
//! parent tree is reduced to its number of entries. Long arrays show their
//! first and last items and a hash of the others, and documents with more
//! than [`FULL_PAGES`] pages show selected pages and a hash of the others, so
//! every value still counts.

use std::collections::{HashMap, HashSet};

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Object, ObjectIdentifier, Stream};
use hayro::hayro_syntax::page::Page;

use super::digest::{Fnv, fnv};
use super::extract::page_lines;

/// Documents with more pages show selected pages, as in the visual suite.
const FULL_PAGES: usize = 24;
/// Longer arrays show this many items at the start and at the end.
const SHOWN_HEAD: usize = 8;
const SHOWN_TAIL: usize = 2;
/// Arrays of plain values up to this width are written on one line.
const INLINE_WIDTH: usize = 100;

/// Back links and stream encoding details.
const SKIPPED: [&[u8]; 8] = [
    b"DL",
    b"DecodeParms",
    b"Filter",
    b"Last",
    b"Length",
    b"Next",
    b"Parent",
    b"Prev",
];

/// The dictionaries of `/Resources` whose entry names the writer chooses.
const RESOURCE_KINDS: [&[u8]; 7] = [
    b"ColorSpace",
    b"ExtGState",
    b"Font",
    b"Pattern",
    b"Properties",
    b"Shading",
    b"XObject",
];

/// The key under which a resource dictionary of one kind is described.
const RESOURCE_KIND: &[u8] = b" resource kind";

/// The description of `pdf`, headed by `name`.
pub fn describe(name: &str, pdf: &[u8]) -> String {
    let text = page_lines(pdf);
    let document = Pdf::new(pdf.to_vec()).expect("hayro parses the PDF");
    let pages = document.pages();
    let mut walker = Walker::new(&document);
    walker.document();
    for (index, page) in pages.iter().enumerate() {
        walker.page(index + 1, page);
    }
    walker.pass = Pass::Print;
    let catalog = walker.document();
    let descriptions: Vec<Vec<String>> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| walker.page(index + 1, page))
        .collect();
    let count = pages.len();
    let shown = shown_pages(count);
    let mut hidden = Fnv::default();
    let mut out = format!(
        "{name}: {count} {}, {}\n",
        if count == 1 { "page" } else { "pages" },
        version(&document)
    );
    out.push_str(&info(&document));
    push_lines(&mut out, &catalog);
    for ((index, mut description), lines) in descriptions.into_iter().enumerate().zip(text) {
        description.push("  text".to_owned());
        description.extend(lines.iter().map(|line| format!("    {line:?}")));
        if shown.contains(&index) {
            push_lines(&mut out, &description);
        } else {
            hidden.write(description.join("\n").as_bytes());
            hidden.write(b"\n");
        }
    }
    if shown.len() < count {
        let numbers: Vec<String> = shown.iter().map(|index| (index + 1).to_string()).collect();
        out.push_str(&format!(
            "shown pages: {}; the others hash to FNV-1a {:016x}\n",
            numbers.join(", "),
            hidden.finish()
        ));
    }
    out.replace(
        &format!("RentnerPDF {}", env!("CARGO_PKG_VERSION")),
        "RentnerPDF (version)",
    )
}

/// The pages (from 0) a `count`-page document shows.
fn shown_pages(count: usize) -> Vec<usize> {
    if count <= FULL_PAGES {
        return (0..count).collect();
    }
    let mut pages = vec![0, 1, count / 2, count - 2, count - 1];
    pages.dedup();
    pages
}

fn push_lines(out: &mut String, lines: &[String]) {
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
}

/// `PDF 1.7` for `Pdf17`.
fn version(pdf: &Pdf) -> String {
    let debug = format!("{:?}", pdf.version());
    match debug.strip_prefix("Pdf").map(str::as_bytes) {
        Some(&[major, minor]) => format!("PDF {}.{}", char::from(major), char::from(minor)),
        _ => debug,
    }
}

/// The entries of the document information dictionary.
fn info(pdf: &Pdf) -> String {
    let metadata = pdf.metadata();
    let mut out = String::from("info\n");
    for (key, value) in [
        ("Title", &metadata.title),
        ("Author", &metadata.author),
        ("Subject", &metadata.subject),
        ("Keywords", &metadata.keywords),
        ("Creator", &metadata.creator),
        ("Producer", &metadata.producer),
    ] {
        if let Some(value) = value {
            out.push_str(&format!("  /{key} {}\n", text_string(value)));
        }
    }
    for (key, date) in [
        ("CreationDate", metadata.creation_date),
        ("ModDate", metadata.modification_date),
    ] {
        if let Some(date) = date {
            out.push_str(&format!(
                "  /{key} {:04}-{:02}-{:02}T{:02}:{:02}:{:02}{:+03}:{:02}\n",
                date.year,
                date.month,
                date.day,
                date.hour,
                date.minute,
                date.second,
                date.utc_offset_hour,
                date.utc_offset_minute
            ));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    /// Counts the references to every object.
    Count,
    /// Describes, labelling the objects referenced more than once.
    Print,
    /// Describes without labels, to order the entries of a resource dictionary.
    Probe,
}

/// A described value: one line, or a head and the lines below it.
#[derive(Clone)]
enum Text {
    Line(String),
    Block(String, Vec<String>),
}

impl Text {
    fn lines(self) -> Vec<String> {
        let mut lines = Vec::new();
        entry(&mut lines, "", self);
        lines
    }
}

/// Appends `text` under `prefix`, the key or list marker it belongs to.
fn entry(lines: &mut Vec<String>, prefix: &str, text: Text) {
    match text {
        Text::Line(value) => lines.push(join(prefix, &value)),
        Text::Block(head, block) => {
            lines.push(join(prefix, &head));
            lines.extend(block.into_iter().map(|line| format!("  {line}")));
        }
    }
}

fn join(first: &str, second: &str) -> String {
    match (first.is_empty(), second.is_empty()) {
        (_, true) => first.to_owned(),
        (true, false) => second.to_owned(),
        (false, false) => format!("{first} {second}"),
    }
}

fn labelled(label: usize, text: Text) -> Text {
    let label = format!("@{label}");
    match text {
        Text::Line(value) => Text::Line(join(&label, &value)),
        Text::Block(head, lines) => Text::Block(join(&label, &head), lines),
    }
}

struct Walker<'a> {
    pdf: &'a Pdf,
    pass: Pass,
    /// Page objects and their numbers (from 1).
    pages: HashMap<ObjectIdentifier, usize>,
    counts: HashMap<ObjectIdentifier, usize>,
    labels: HashMap<ObjectIdentifier, usize>,
    /// Probe descriptions of indirect objects, and the objects being probed.
    probes: HashMap<ObjectIdentifier, Text>,
    probing: HashSet<ObjectIdentifier>,
    /// Data descriptions of streams.
    data: HashMap<ObjectIdentifier, Vec<String>>,
}

impl<'a> Walker<'a> {
    fn new(pdf: &'a Pdf) -> Self {
        let pages = pdf
            .pages()
            .iter()
            .enumerate()
            .filter_map(|(index, page)| page.raw().obj_id().map(|id| (id, index + 1)))
            .collect();
        Self {
            pdf,
            pass: Pass::Count,
            pages,
            counts: HashMap::new(),
            labels: HashMap::new(),
            probes: HashMap::new(),
            probing: HashSet::new(),
            data: HashMap::new(),
        }
    }

    /// The catalog without its page tree.
    fn document(&mut self) -> Vec<String> {
        let root = self.pdf.xref().root_id();
        let mut lines = vec!["catalog".to_owned()];
        match self.pdf.xref().get::<Dict<'a>>(root) {
            Some(catalog) => {
                let mut entries = Vec::new();
                self.entries(&catalog, b"catalog", &mut entries);
                lines.extend(entries.into_iter().map(|line| format!("  {line}")));
            }
            None => lines.push("  missing".to_owned()),
        }
        lines
    }

    fn page(&mut self, number: usize, page: &Page<'a>) -> Vec<String> {
        let mut entries = Vec::new();
        self.entries(page.raw(), b"page", &mut entries);
        let mut lines = vec![format!("page {number}")];
        lines.extend(entries.into_iter().map(|line| format!("  {line}")));
        lines
    }

    fn entries(&mut self, dict: &Dict<'a>, key: &[u8], lines: &mut Vec<String>) {
        let mut entries: Vec<_> = dict.entries().collect();
        // What the dictionary is comes first, the rest stays sorted by key.
        entries.sort_by_key(|(name, _)| match name.as_ref() {
            b"Type" => 0,
            b"Subtype" => 1,
            b"S" => 2,
            _ => 3,
        });
        for (name, value) in entries {
            let name: &[u8] = name.as_ref();
            let back_link = name == b"P" && value.as_obj_ref().is_some();
            let page_tree = key == b"catalog" && name == b"Pages";
            if SKIPPED.contains(&name) || back_link || page_tree {
                continue;
            }
            let text = match name {
                b"First" => self.chain(value),
                b"ParentTree" => Text::Line(format!("{} entries", self.number_tree_size(value))),
                b"Contents" if key == b"page" => Text::Line("content".to_owned()),
                _ => self.value(value, child_key(key, name)),
            };
            entry(lines, &name_text(name), text);
        }
    }

    fn value(&mut self, value: MaybeRef<Object<'a>>, key: &[u8]) -> Text {
        match value {
            MaybeRef::Ref(reference) => self.reference(reference.into(), key),
            MaybeRef::NotRef(object) => self.object(object, key),
        }
    }

    fn reference(&mut self, id: ObjectIdentifier, key: &[u8]) -> Text {
        if let Some(page) = self.pages.get(&id) {
            return Text::Line(format!("page {page}"));
        }
        match self.pass {
            Pass::Count => {
                let count = self.counts.entry(id).or_insert(0);
                *count += 1;
                if *count > 1 {
                    return Text::Line(String::new());
                }
                self.resolve(id, key)
            }
            Pass::Print => {
                if let Some(label) = self.labels.get(&id) {
                    return Text::Line(format!("@{label}"));
                }
                if self.counts.get(&id).copied().unwrap_or(0) < 2 {
                    return self.resolve(id, key);
                }
                let label = self.labels.len() + 1;
                self.labels.insert(id, label);
                let text = self.resolve(id, key);
                labelled(label, text)
            }
            Pass::Probe => {
                if let Some(text) = self.probes.get(&id) {
                    return text.clone();
                }
                if !self.probing.insert(id) {
                    return Text::Line("@cycle".to_owned());
                }
                let text = self.resolve(id, key);
                self.probing.remove(&id);
                self.probes.insert(id, text.clone());
                text
            }
        }
    }

    fn resolve(&mut self, id: ObjectIdentifier, key: &[u8]) -> Text {
        match self.pdf.xref().get::<Object<'a>>(id) {
            Some(object) => self.object(object, key),
            None => Text::Line("missing".to_owned()),
        }
    }

    fn object(&mut self, object: Object<'a>, key: &[u8]) -> Text {
        match object {
            Object::Null(_) => Text::Line("null".to_owned()),
            Object::Boolean(value) => Text::Line(value.to_string()),
            Object::Number(number) => Text::Line(number_text(number.as_f64())),
            Object::String(string) => Text::Line(text_string(string.as_bytes())),
            Object::Name(name) => Text::Line(name_text(name.as_ref())),
            Object::Dict(dict) if key == RESOURCE_KIND => self.resources(&dict),
            Object::Dict(dict) => {
                let mut lines = Vec::new();
                self.entries(&dict, key, &mut lines);
                if lines.is_empty() {
                    return Text::Line("<<>>".to_owned());
                }
                Text::Block(String::new(), lines)
            }
            Object::Array(array) => self.array(&array, key),
            Object::Stream(stream) => self.stream(&stream, key),
        }
    }

    fn array(&mut self, array: &Array<'a>, key: &[u8]) -> Text {
        let items: Vec<Text> = array.raw_iter().map(|item| self.value(item, key)).collect();
        let inline: Option<Vec<String>> = items
            .iter()
            .map(|item| match item {
                Text::Line(value) => Some(value.clone()),
                Text::Block(..) => None,
            })
            .collect();
        if let Some(values) = inline {
            let joined = values.join(" ");
            if joined.len() <= INLINE_WIDTH {
                return Text::Line(format!("[{joined}]"));
            }
            return Text::Line(format!(
                "[{} items, FNV-1a {:016x}]",
                values.len(),
                fnv(joined.as_bytes())
            ));
        }
        let count = items.len();
        let abridged = count > SHOWN_HEAD + SHOWN_TAIL + 1;
        let mut lines = Vec::new();
        let mut hidden = Fnv::default();
        for (index, item) in items.into_iter().enumerate() {
            if abridged && index >= SHOWN_HEAD && index < count - SHOWN_TAIL {
                for line in item.lines() {
                    hidden.write(line.as_bytes());
                    hidden.write(b"\n");
                }
                if index == count - SHOWN_TAIL - 1 {
                    lines.push(format!(
                        "… {} more items, FNV-1a {:016x}",
                        count - SHOWN_HEAD - SHOWN_TAIL,
                        hidden.finish()
                    ));
                }
                continue;
            }
            entry(&mut lines, "-", item);
        }
        Text::Block(String::new(), lines)
    }

    /// The entries of a resource dictionary of one kind, by description.
    fn resources(&mut self, dict: &Dict<'a>) -> Text {
        let mut names: Vec<(String, Vec<u8>)> = Vec::new();
        for (name, value) in dict.entries() {
            let order = if self.pass == Pass::Print {
                self.probe(value).lines().join("\n")
            } else {
                String::new()
            };
            names.push((order, name.as_ref().to_vec()));
        }
        names.sort();
        let mut lines = Vec::new();
        for (_, name) in names {
            if let Some(value) = dict.get_raw::<Object<'a>>(&name) {
                let text = self.value(value, b"");
                entry(&mut lines, "-", text);
            }
        }
        Text::Block(String::new(), lines)
    }

    fn probe(&mut self, value: MaybeRef<Object<'a>>) -> Text {
        let pass = std::mem::replace(&mut self.pass, Pass::Probe);
        let text = self.value(value, b"");
        self.pass = pass;
        text
    }

    /// The items of an outline chain: `first`, then each item's `/Next`.
    fn chain(&mut self, first: MaybeRef<Object<'a>>) -> Text {
        let mut lines = Vec::new();
        let mut seen = HashSet::new();
        let mut next = Some(first);
        while let Some(item) = next.take() {
            let dict = match &item {
                MaybeRef::Ref(reference) => {
                    if !seen.insert(ObjectIdentifier::from(*reference)) {
                        break;
                    }
                    self.pdf.xref().get::<Dict<'a>>((*reference).into())
                }
                MaybeRef::NotRef(Object::Dict(dict)) => Some(dict.clone()),
                MaybeRef::NotRef(_) => None,
            };
            let text = self.value(item, b"outline item");
            entry(&mut lines, "-", text);
            next = dict.and_then(|dict| dict.get_raw::<Object<'a>>(b"Next"));
        }
        Text::Block(String::new(), lines)
    }

    /// The number of entries of the number tree `tree`.
    fn number_tree_size(&self, tree: MaybeRef<Object<'a>>) -> usize {
        let dict = match tree {
            MaybeRef::Ref(reference) => self.pdf.xref().get::<Dict<'a>>(reference.into()),
            MaybeRef::NotRef(Object::Dict(dict)) => Some(dict),
            MaybeRef::NotRef(_) => None,
        };
        let Some(dict) = dict else {
            return 0;
        };
        let leaves = dict
            .get::<Array<'a>>(b"Nums")
            .map_or(0, |nums| nums.raw_iter().count() / 2);
        let kids: usize = dict.get_raw::<Array<'a>>(b"Kids").map_or(0, |kids| {
            let kids = match kids {
                MaybeRef::Ref(reference) => self.pdf.xref().get::<Array<'a>>(reference.into()),
                MaybeRef::NotRef(kids) => Some(kids),
            };
            kids.map_or(0, |kids| {
                kids.raw_iter().map(|kid| self.number_tree_size(kid)).sum()
            })
        });
        leaves + kids
    }

    fn stream(&mut self, stream: &Stream<'a>, key: &[u8]) -> Text {
        let dict = stream.dict();
        let mut lines = Vec::new();
        self.entries(dict, b"stream", &mut lines);
        let name = |key: &[u8]| dict.get::<hayro::hayro_syntax::object::Name<'_>>(key);
        let subtype = name(b"Subtype");
        let content = key == b"Contents"
            || subtype.as_deref() == Some(b"Form".as_slice())
            || dict.contains_key(b"PatternType");
        if content {
            lines.push("content".to_owned());
        } else if matches!(key, b"ToUnicode" | b"Encoding" | b"UseCMap") {
            lines.push("cmap".to_owned());
        } else if self.pass != Pass::Count {
            let id = stream.obj_id();
            let data = match self.data.get(&id) {
                Some(data) => data.clone(),
                None => {
                    let metadata = name(b"Type").as_deref() == Some(b"Metadata".as_slice());
                    let data = stream_data(stream, metadata);
                    self.data.insert(id, data.clone());
                    data
                }
            };
            lines.extend(data);
        }
        Text::Block("stream".to_owned(), lines)
    }
}

/// The key a child value is described under.
fn child_key<'k>(parent: &[u8], name: &'k [u8]) -> &'k [u8] {
    match parent {
        // Glyph descriptions of a Type 3 font are content streams.
        b"CharProcs" => b"Contents",
        // `/DR` holds the default resources of interactive forms.
        b"Resources" | b"DR" if RESOURCE_KINDS.contains(&name) => RESOURCE_KIND,
        _ => name,
    }
}

/// XMP packets as text, other data by its decoded length and hash.
fn stream_data(stream: &Stream<'_>, metadata: bool) -> Vec<String> {
    match stream.decoded_data() {
        Ok(data) if metadata => {
            let mut lines = vec!["xmp".to_owned()];
            lines.extend(
                xmp_lines(&String::from_utf8_lossy(&data))
                    .into_iter()
                    .map(|line| format!("  {line}")),
            );
            lines
        }
        Ok(data) => vec![format!(
            "data {} bytes, FNV-1a {:016x}",
            data.len(),
            fnv(&data)
        )],
        Err(_) => {
            let raw = stream.raw_data();
            vec![format!(
                "encoded data {:?} {} bytes, FNV-1a {:016x}",
                stream.filters().as_slice(),
                raw.len(),
                fnv(&raw)
            )]
        }
    }
}

/// An XMP packet with one element per line, indented by its depth.
fn xmp_lines(packet: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut depth = 0_usize;
    for piece in packet.replace("><", ">\n<").lines().map(str::trim) {
        if piece.is_empty() {
            continue;
        }
        let closing = piece.starts_with("</");
        if closing {
            depth = depth.saturating_sub(1);
        }
        let piece = file_id(piece).unwrap_or_else(|| piece.to_owned());
        lines.push(format!("{}{piece}", "  ".repeat(depth)));
        let opening = piece.starts_with('<')
            && !closing
            && !piece.starts_with("<?")
            && !piece.ends_with("/>")
            && !piece.contains("</");
        if opening {
            depth += 1;
        }
    }
    lines
}

/// The XMP elements that hold a file identifier.
const FILE_IDS: [&str; 3] = [
    "<xmpMM:DocumentID>",
    "<xmpMM:InstanceID>",
    "<stEvt:instanceID>",
];

/// An XMP element holding a file identifier, with the identifier replaced
/// and a suffix such as `_source` kept.
fn file_id(piece: &str) -> Option<String> {
    let open = FILE_IDS.iter().find(|open| piece.starts_with(**open))?;
    let close = piece.rfind("</")?;
    let value = piece.get(open.len()..close)?;
    let suffix = value.find('_').map_or("", |index| &value[index..]);
    Some(format!("{open}(file ID){suffix}{}", &piece[close..]))
}

/// A number rounded to three decimals, without trailing zeros.
fn number_text(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0".to_owned();
    }
    let text = format!("{rounded:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A name, with a font subset tag (`ABCDEF+`) replaced.
fn name_text(name: &[u8]) -> String {
    let subset = name.len() > 7 && name[..6].iter().all(u8::is_ascii_uppercase) && name[6] == b'+';
    let name = if subset { &name[7..] } else { name };
    format!(
        "/{}{}",
        if subset { "SUBSET+" } else { "" },
        String::from_utf8_lossy(name)
    )
}

/// A text string in UTF-16, UTF-8 or a readable 8-bit encoding, quoted;
/// other strings by their length and hash.
fn text_string(bytes: &[u8]) -> String {
    if let Some(utf16) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair))
            .collect();
        return format!("{:?}", String::from_utf16_lossy(&units));
    }
    if let Some(utf8) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return format!("{:?}", String::from_utf8_lossy(utf8));
    }
    let readable = bytes
        .iter()
        .all(|&byte| matches!(byte, b'\t' | b'\n' | b'\r' | 0x20..=0x7e | 0xa0..=0xff));
    if readable {
        return format!(
            "{:?}",
            bytes
                .iter()
                .map(|&byte| char::from(byte))
                .collect::<String>()
        );
    }
    format!("<{} bytes, FNV-1a {:016x}>", bytes.len(), fnv(bytes))
}
