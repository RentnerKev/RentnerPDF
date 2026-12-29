//! The draw list of a document.
//!
//! Layout of the list, little-endian, with LEB128 counts:
//!
//! 1. `RPDL`, the version (`u16`) and the page sizes as runs of equal pages.
//! 2. The outline: its hash and, unless the client has it, the entries.
//! 3. Fonts: key, units per em, ascent, descent and the outlines of glyphs the
//!    client lacks.
//! 4. Resources the client lacks: content hash, kind and bytes.
//! 5. The requested pages: index, hash and, unless the client has it, the
//!    content.
//!
//! A page names its fonts and resources by their keys, so its bytes do not
//! depend on the rest of the document and their hash identifies it.

use std::borrow::Cow;
use std::hash::Hash;

use crate::assets::Assets;
use crate::display::{Anchor, DisplayPage, OutlineEntry, Position};
use crate::error::Error;
use crate::hash::{FxHashMap, SipHasher13};
use crate::layout::Prepared;
use crate::text::TextContext;

use super::PREVIEW_VERSION;
use super::forms::Fields;
use super::glyphs::Fonts;
use super::graphic::Graphics;
use super::page::PageWriter;
use super::request::PreviewRequest;
use super::sink::Sink;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    /// An image file.
    Image = 1,
    /// The operations of an SVG drawing or a color glyph.
    Graphic = 2,
    /// A page of a PDF file for a client that draws it itself: the page's
    /// index and the file.
    #[cfg_attr(feature = "viewer", expect(dead_code, reason = "the engine draws it"))]
    Document = 3,
    /// An image of a PDF page at the scale of the request.
    #[cfg_attr(
        not(feature = "viewer"),
        expect(dead_code, reason = "the client draws it")
    )]
    Raster = 4,
}

/// Which content of the document a resource is.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Source {
    Image(u32),
    Letterhead {
        asset: u32,
        page: u32,
    },
    Glyph {
        slot: usize,
        glyph: u16,
        color: [u8; 3],
    },
}

struct Resource<'a> {
    hash: u128,
    kind: Kind,
    data: Cow<'a, [u8]>,
    /// Whether an encoded page shows it.
    used: bool,
}

struct EncodedPage {
    index: usize,
    hash: u64,
    /// `None` for a page the client holds.
    data: Option<Vec<u8>>,
}

pub(super) struct Encoder<'a> {
    pub(super) assets: &'a Assets<'a>,
    pub(super) sources: &'a [Vec<u8>],
    pub(super) request: &'a PreviewRequest,
    pub(super) fonts: Fonts<'a>,
    pub(super) graphics: Graphics<'a>,
    pub(super) anchors: FxHashMap<String, Position>,
    /// Width and height of every page of the document.
    pub(super) sizes: Vec<(f32, f32)>,
    resources: Vec<Resource<'a>>,
    resource_ids: FxHashMap<Source, Option<usize>>,
    pages: Vec<EncodedPage>,
    /// Whether a page has content without an equivalent in the list.
    pub(super) unsupported: bool,
}

impl<'a> Encoder<'a> {
    pub(super) fn new(
        text: TextContext<'a>,
        assets: &'a Assets<'a>,
        sources: &'a [Vec<u8>],
        request: &'a PreviewRequest,
        layout: &Prepared,
    ) -> Self {
        Self {
            assets,
            sources,
            request,
            fonts: Fonts::new(text.fonts),
            graphics: Graphics::new(text, assets),
            anchors: FxHashMap::default(),
            sizes: (0..layout.page_count())
                .map(|index| layout.page_size(index).unwrap_or_default())
                .collect(),
            resources: Vec::new(),
            resource_ids: FxHashMap::default(),
            pages: Vec::new(),
            unsupported: false,
        }
    }

    pub(super) fn anchors(&mut self, anchors: Vec<Anchor>) {
        self.anchors = anchors
            .into_iter()
            .map(|anchor| (anchor.name, anchor.position))
            .collect();
    }

    pub(super) fn outline(&self, entries: &[OutlineEntry]) -> Sink {
        let mut content = Sink::default();
        content.count(entries.len());
        for entry in entries {
            content.block(entry.title.as_bytes());
            content.u8(entry.level);
            content.count(entry.position.page);
            content.f32s(&[entry.position.x, entry.position.y]);
        }
        let hash = content_hash(&[content.bytes()]) as u64;
        let mut out = Sink::default();
        out.raw(&hash.to_le_bytes());
        let known = self.request.known_outline == hash;
        out.u8(u8::from(!known));
        if !known {
            out.raw(content.bytes());
        }
        out
    }

    pub(super) fn page(
        &mut self,
        index: usize,
        page: &DisplayPage,
        fields: &Fields<'_>,
    ) -> Result<(), Error> {
        let mut writer = PageWriter::new(self);
        writer.page(page)?;
        fields.draw(index, page, &mut writer)?;
        let written = writer.finish();
        let hash = content_hash(&[&written.data]) as u64;
        let known = self.request.known_pages.contains(&hash);
        if !known {
            for (slot, glyph) in written.glyphs {
                self.fonts.add(slot, glyph);
            }
            for resource in written.resources {
                if let Some(resource) = self.resources.get_mut(resource) {
                    resource.used = true;
                }
            }
        }
        self.pages.push(EncodedPage {
            index,
            hash,
            data: (!known).then_some(written.data),
        });
        Ok(())
    }

    /// Reads a resource once; `None` for content the engine cannot provide.
    pub(super) fn resource(
        &mut self,
        source: Source,
        read: impl FnOnce(&mut Self) -> Result<Option<(u128, Kind, Cow<'a, [u8]>)>, Error>,
    ) -> Result<Option<usize>, Error> {
        if let Some(&index) = self.resource_ids.get(&source) {
            return Ok(index);
        }
        let index = read(self)?.map(|(hash, kind, data)| {
            self.resources.push(Resource {
                hash,
                kind,
                data,
                used: false,
            });
            self.resources.len() - 1
        });
        self.resource_ids.insert(source, index);
        Ok(index)
    }

    pub(super) fn resource_hash(&self, index: usize) -> u128 {
        self.resources
            .get(index)
            .map_or(0, |resource| resource.hash)
    }

    /// `None` when a page has content that only the PDF shows.
    pub(super) fn finish(self, outline: &Sink) -> Option<Vec<u8>> {
        if self.unsupported || self.graphics.unsupported {
            return None;
        }
        let mut out = Sink::default();
        out.raw(b"RPDL");
        out.raw(&PREVIEW_VERSION.to_le_bytes());
        let runs: Vec<_> = self.sizes.chunk_by(|a, b| a == b).collect();
        out.count(runs.len());
        for run in runs {
            let (width, height) = run.first().copied().unwrap_or_default();
            out.count(run.len());
            out.f32s(&[width, height]);
        }
        out.raw(outline.bytes());
        self.fonts.write(&mut out, self.request);
        let mut sent = std::collections::HashSet::new();
        let missing: Vec<_> = self
            .resources
            .iter()
            .filter(|resource| {
                resource.used
                    && !self.request.known_resources.contains(&resource.hash)
                    && sent.insert(resource.hash)
            })
            .collect();
        out.count(missing.len());
        for resource in missing {
            out.raw(&resource.hash.to_le_bytes());
            out.u8(resource.kind as u8);
            out.block(&resource.data);
        }
        out.count(self.pages.len());
        for page in &self.pages {
            out.count(page.index);
            out.raw(&page.hash.to_le_bytes());
            out.u8(u8::from(page.data.is_some()));
            if let Some(data) = &page.data {
                out.block(data);
            }
        }
        Some(out.into_bytes())
    }
}

pub(super) fn content_hash(parts: &[&[u8]]) -> u128 {
    let mut state = SipHasher13::new();
    parts.hash(&mut state);
    state.finish128()
}
