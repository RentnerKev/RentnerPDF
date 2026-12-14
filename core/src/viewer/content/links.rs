use std::borrow::Cow;

use crate::geometry::{Affine, Point, Rect};
use crate::hash::{FxHashMap, FxHashSet};
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object};

use super::{Collector, Document, Error, LinkDestination, MAX_REGION_BYTES, uri};

const MAX_LINK_WORK: usize = 8 * 1024 * 1024;
const MAX_NAME_DEPTH: usize = 32;

pub(super) fn collect_annotation(
    annotation: &Dict,
    transform: Affine,
    size: (f64, f64),
    resolver: &mut Destinations<'_>,
    collector: &mut Collector,
) -> Result<(), Error> {
    // Hidden and NoView are ignored by the interpreter as well.
    if annotation.get::<u32>(b"F").unwrap_or(0) & ((1 << 1) | (1 << 5)) != 0 {
        return Ok(());
    }
    let Some(rect) = annotation.get::<crate::pdf::syntax::Rect>(b"Rect") else {
        return Ok(());
    };
    let rect = transform.transform_rect_bbox(Rect::new(rect.x0, rect.y0, rect.x1, rect.y1));
    if let Some(destination) = resolver.action(annotation, true)? {
        collector.link(rect, destination, size)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum NodeKey {
    Ref(ObjRef),
    Inline(usize),
}

struct CachedRoots {
    dests: Option<Dict>,
    name_tree: Option<(Dict, Option<ObjRef>)>,
    base: Option<String>,
}

pub(super) struct Destinations<'a> {
    document: &'a Document,
    remaining: usize,
    roots: Option<CachedRoots>,
    leaf_cache: FxHashMap<NodeKey, FxHashMap<Vec<u8>, MaybeRef<Object>>>,
}

impl<'a> Destinations<'a> {
    pub(super) fn new(document: &'a Document) -> Self {
        Self {
            document,
            remaining: MAX_LINK_WORK,
            roots: None,
            leaf_cache: FxHashMap::default(),
        }
    }

    pub(super) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.max(1))
            .ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn action(
        &mut self,
        annotation: &Dict,
        allow_uri: bool,
    ) -> Result<Option<LinkDestination>, Error> {
        if let Some(action) = annotation.get::<Dict>(b"A") {
            self.charge(action.data().len())?;
            if allow_uri && action.name_eq(b"S", b"URI") {
                let Some(Object::String(href)) = action.get(b"URI") else {
                    return Ok(None);
                };
                self.charge(href.len())?;
                let href: Cow<'_, str> = match std::str::from_utf8(&href) {
                    Ok(uri_str) => Cow::Borrowed(uri_str.trim_start_matches('\u{FEFF}')),
                    Err(_) => Cow::Owned(decode_text(&href)),
                };
                let href = href.trim();
                if href.is_empty() || href.len() > MAX_REGION_BYTES {
                    return Ok(None);
                }
                // Never reinterpret a rejected scheme as a path on the base host.
                if href
                    .split(['/', '?', '#'])
                    .next()
                    .is_some_and(|s| s.contains(':'))
                {
                    return Ok(uri(href));
                }
                self.ensure_roots()?;
                let Some(base) = self.roots.as_ref().and_then(|roots| roots.base.as_deref()) else {
                    return Ok(None);
                };
                let destination = relative_uri(base, href);
                self.charge(base.len())?;
                return Ok(destination);
            }
            if action.name_eq(b"S", b"GoTo") {
                return self.destination(action.get(b"D"));
            }
            return Ok(None);
        }
        self.destination(annotation.get(b"Dest"))
    }

    fn destination(&mut self, value: Option<Object>) -> Result<Option<LinkDestination>, Error> {
        let value = match value {
            Some(Object::Name(name) | Object::String(name)) => self.named(&name)?,
            other => other,
        };
        let value = match value {
            Some(Object::Dict(dict)) => {
                self.charge(dict.data().len())?;
                dict.get(b"D")
            }
            other => other,
        };
        let Some(Object::Array(array)) = value else {
            return Ok(None);
        };
        self.charge(array.data().len())?;
        Ok(self.explicit(&array))
    }

    fn explicit(&self, array: &Array) -> Option<LinkDestination> {
        let mut entries = array.raw_iter();
        let MaybeRef::Ref(reference) = entries.next()? else {
            return None;
        };
        let index = *self
            .document
            .destination_pages
            .get_or_init(|| {
                self.document
                    .indexed
                    .pages()
                    .iter()
                    .enumerate()
                    .filter_map(|(index, page)| Some((page.raw().owner()?, index)))
                    .collect()
            })
            .get(&reference)?;
        let Object::Name(kind) = self.resolve(entries.next()?)? else {
            return None;
        };
        let coordinate =
            |value: Option<MaybeRef<Object>>| match value.and_then(|value| self.resolve(value)) {
                Some(Object::Number(value)) if value.is_finite() => Some(value),
                _ => None,
            };
        let page = self.document.indexed.pages().get(index)?;
        let transform = page.initial_transform(true);
        let (width, height) = page.render_dimensions();
        let bounded = |value: f64, length: f32| {
            (value.is_finite() && length.is_finite()).then(|| value.max(0.0).min(f64::from(length)))
        };
        if kind == b"FitR" {
            let [left, bottom, right, top] = std::array::from_fn(|_| coordinate(entries.next()));
            let (left, top) = match (left, bottom, right, top) {
                (Some(left), Some(bottom), Some(right), Some(top)) => {
                    let rect = transform.transform_rect_bbox(Rect::new(left, bottom, right, top));
                    (bounded(rect.x0, width), bounded(rect.y0, height))
                }
                _ => (None, None),
            };
            return Some(LinkDestination::Page { index, left, top });
        }
        let (x, y) = match kind.as_slice() {
            b"XYZ" => (coordinate(entries.next()), coordinate(entries.next())),
            b"FitH" | b"FitBH" => (None, coordinate(entries.next())),
            b"FitV" | b"FitBV" => (coordinate(entries.next()), None),
            b"Fit" | b"FitB" => (None, None),
            _ => return None,
        };
        let crop = page.clipped_box();
        let point = transform * Point::new(x.unwrap_or(crop.x0), y.unwrap_or(crop.y1));
        // Rotation swaps which displayed axis a null PDF operand leaves unspecified.
        let (left, top) = if matches!(page.rotation(), 90 | 270) {
            (y, x)
        } else {
            (x, y)
        };
        Some(LinkDestination::Page {
            index,
            left: left.and_then(|_| bounded(point.x, width)),
            top: top.and_then(|_| bounded(point.y, height)),
        })
    }

    fn resolve(&self, value: MaybeRef<Object>) -> Option<Object> {
        match value {
            MaybeRef::Ref(reference) => self.document.indexed.xref().get(reference),
            MaybeRef::NotRef(value) => Some(value),
        }
    }

    fn ensure_roots(&mut self) -> Result<(), Error> {
        if self.roots.is_some() {
            return Ok(());
        }
        let index = self.document.indexed.xref();
        let Some(catalog) = index.get::<Dict>(index.root()) else {
            self.roots = Some(CachedRoots {
                dests: None,
                name_tree: None,
                base: None,
            });
            return Ok(());
        };
        self.charge(catalog.data().len())?;
        let dests = catalog.get::<Dict>(b"Dests");
        if let Some(d) = &dests {
            self.charge(d.data().len())?;
        }
        let name_tree = catalog.get::<Dict>(b"Names").and_then(|names| {
            let reference = names.get_ref(b"Dests");
            let dict = names.get::<Dict>(b"Dests")?;
            Some((dict, reference))
        });
        let base =
            catalog
                .get::<Dict>(b"URI")
                .and_then(|dict| match dict.get::<Object>(b"Base")? {
                    Object::String(value) if value.len() <= MAX_REGION_BYTES => {
                        String::from_utf8(value).ok()
                    }
                    _ => None,
                });
        self.roots = Some(CachedRoots {
            dests,
            name_tree,
            base,
        });
        Ok(())
    }

    fn named(&mut self, name: &[u8]) -> Result<Option<Object>, Error> {
        self.charge(name.len())?;
        self.ensure_roots()?;
        if let Some(dests) = self.roots.as_ref().and_then(|r| r.dests.as_ref())
            && let Some(value) = dests.get(name)
        {
            return Ok(Some(value));
        }
        let Some((tree, tree_ref)) = self.roots.as_ref().and_then(|r| r.name_tree.clone()) else {
            return Ok(None);
        };
        let mut visited = FxHashSet::default();
        if let Some(reference) = tree_ref {
            visited.insert(reference);
        }
        let key = tree_ref.map_or_else(
            || NodeKey::Inline(tree.data().as_ptr() as usize),
            NodeKey::Ref,
        );
        self.name_tree(&tree, key, name, 0, &mut visited)
    }

    fn name_tree(
        &mut self,
        node: &Dict,
        node_key: NodeKey,
        name: &[u8],
        depth: usize,
        visited: &mut FxHashSet<ObjRef>,
    ) -> Result<Option<Object>, Error> {
        if depth >= MAX_NAME_DEPTH {
            return Err(Error::Limit);
        }
        if let Some(leaf) = self.leaf_cache.get(&node_key) {
            return Ok(leaf.get(name).cloned().and_then(|v| self.resolve(v)));
        }
        self.charge(node.data().len())?;
        if let Some(limits) = node.get::<Array>(b"Limits") {
            self.charge(limits.data().len())?;
            let mut limits = limits.iter::<Object>();
            if let (Some(Object::String(min)), Some(Object::String(max))) =
                (limits.next(), limits.next())
                && (name < min.as_slice() || name > max.as_slice())
            {
                return Ok(None);
            }
        }
        if let Some(names) = node.get::<Array>(b"Names") {
            self.charge(names.data().len())?;
            let mut map = FxHashMap::default();
            let mut entries = names.raw_iter();
            while let (Some(key), Some(value)) = (entries.next(), entries.next()) {
                if let Some(Object::String(key)) = self.resolve(key) {
                    self.charge(key.len())?;
                    map.entry(key).or_insert(value);
                }
            }
            let found = map.get(name).cloned().and_then(|v| self.resolve(v));
            self.leaf_cache.insert(node_key, map);
            if found.is_some() {
                return Ok(found);
            }
        }
        if let Some(children) = node.get::<Array>(b"Kids") {
            self.charge(children.data().len())?;
            for entry in children.raw_iter() {
                let (child, child_key) = match entry {
                    MaybeRef::Ref(reference) => {
                        if !visited.insert(reference) {
                            continue;
                        }
                        let Some(child) = self.document.indexed.xref().get::<Dict>(reference)
                        else {
                            continue;
                        };
                        (child, NodeKey::Ref(reference))
                    }
                    MaybeRef::NotRef(Object::Dict(child)) => {
                        let key = NodeKey::Inline(child.data().as_ptr() as usize);
                        (child, key)
                    }
                    MaybeRef::NotRef(_) => continue,
                };
                if let Some(value) = self.name_tree(&child, child_key, name, depth + 1, visited)? {
                    return Ok(Some(value));
                }
            }
        }
        Ok(None)
    }
}

// Resolve web references against the PDF catalog, never the embedding site's URL.
// Only the path participates in dot-segment removal (RFC 3986 §5.2).
fn relative_uri(base: &str, href: &str) -> Option<LinkDestination> {
    let base = base.trim();
    if base.contains('\\')
        || href.contains('\\')
        || base.chars().chain(href.chars()).any(char::is_control)
    {
        return None;
    }
    let (scheme, rest) = base.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    fn authority(s: &str) -> Option<(&str, &str)> {
        let (host, path) = s.split_at(s.find(['/', '?', '#']).unwrap_or(s.len()));
        (!host.is_empty() && !host.contains('@') && !host.contains(char::is_whitespace))
            .then_some((host, path))
    }
    let (host, base_path) = authority(rest)?;
    let (host, base_path, href) = match href.strip_prefix("//") {
        Some(rest) => {
            let (host, path) = authority(rest)?;
            (host, "", path)
        }
        None => (host, base_path, href),
    };
    let origin = format!("{scheme}://{host}");
    let base_path = base_path.split('#').next()?;
    if href.starts_with('#') {
        return uri(&format!("{origin}{base_path}{href}"));
    }
    let base_path = base_path.split('?').next()?;
    let (path, suffix) = href.split_at(href.find(['?', '#']).unwrap_or(href.len()));
    if path.is_empty() {
        return uri(&format!("{origin}{base_path}{suffix}"));
    }
    let dir = if path.starts_with('/') {
        ""
    } else {
        base_path.rsplit_once('/').map_or("", |(dir, _)| dir)
    };
    let mut segments = Vec::new();
    let relative = path.strip_prefix('/').unwrap_or(path);
    for segment in dir.split('/').skip(1).chain(relative.split('/')) {
        match segment {
            "." => {}
            ".." => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    if matches!(path.rsplit('/').next(), Some("." | "..")) {
        segments.push("");
    }
    uri(&format!("{origin}/{}{suffix}", segments.join("/")))
}

pub(super) fn decode_text(bytes: &[u8]) -> String {
    if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (pairs, remainder) = utf16.as_chunks::<2>();
        let units = pairs.iter().map(|&pair| u16::from_be_bytes(pair));
        let mut out: String = char::decode_utf16(units)
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect();
        if !remainder.is_empty() {
            out.push('\u{FFFD}');
        }
        return out;
    }
    if let Some(utf8) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(utf8).into_owned();
    }
    if bytes.iter().all(|&b| (0x20..0x7F).contains(&b))
        && let Ok(ascii) = std::str::from_utf8(bytes)
    {
        return ascii.to_owned();
    }
    const ACCENTS: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const PDF_PUNCTUATION: [char; 31] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž',
    ];
    bytes
        .iter()
        .map(|&byte| match byte {
            0x18..=0x1F => ACCENTS[usize::from(byte - 0x18)],
            0x80..=0x9E => PDF_PUNCTUATION[usize::from(byte - 0x80)],
            0xA0 => '€',
            _ => char::from(byte),
        })
        .collect()
}
