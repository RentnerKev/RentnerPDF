//! Font resources for appearances in a filled PDF revision.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::data::Data;
use crate::fonts::sfnt::UnicodeMap;
use crate::hash::FxHashMap;
use crate::interpreter::font::{BfString, FontCache, GlyphId};
use crate::interpreter::syntax::object::{Dict as InterpretedDict, ObjectIdentifier};
use crate::interpreter::{FontResolverFn, FormCMap, helvetica_win_ansi_width};
use crate::pdf::syntax::import_resources;
use crate::pdf::syntax::object::{Array, Dict, ObjRef, Stream};
use crate::pdf::text::{CidFont, Font};
use crate::pdf::writer::Ref;

use super::export::Update;
use super::{Document, Error, FieldType, Widget};

const MAX_SOURCE_FONTS: usize = 32;
const MAX_SOURCE_CMAP_BYTES: usize = 1024 * 1024;
const MAX_FONT_WORK: usize = 16 * 1024 * 1024;

pub(super) struct Fonts<'a> {
    document: &'a Document,
    fallback_data: Option<Data>,
    fallback: Option<Fallback>,
    edited_annotations: Vec<Dict>,
    source: Option<FxHashMap<char, Glyph>>,
}

struct Fallback {
    reference: Option<ObjRef>,
    font: CidFont,
    cmap: UnicodeMap,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Resource {
    Helvetica,
    Composite(ObjRef),
}

#[derive(Clone, Copy)]
pub(super) struct Glyph {
    pub(super) resource: Resource,
    pub(super) code: u16,
    pub(super) actual_text: Option<char>,
    /// Horizontal advance in thousandths of an em.
    pub(super) advance: f64,
}

impl Resource {
    pub(super) fn write_name(self, out: &mut String) {
        use std::fmt::Write as _;
        match self {
            Self::Helvetica => out.push_str("/RVF"),
            Self::Composite(reference) => {
                let _ = write!(out, "/RVF{}", reference.obj_number);
            }
        }
    }

    pub(super) fn write_font(self, out: &mut String) {
        use std::fmt::Write as _;
        self.write_name(out);
        match self {
            Self::Helvetica => out.push_str(
                " << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            ),
            Self::Composite(reference) => {
                let _ = write!(out, " {} {} R", reference.obj_number, reference.generation);
            }
        }
    }
}

impl<'a> Fonts<'a> {
    pub(super) fn new<'w>(
        document: &'a Document,
        fallback_data: Option<Data>,
        edited_widgets: impl Iterator<Item = &'w Widget>,
    ) -> Self {
        Self {
            document,
            fallback_data,
            fallback: None,
            edited_annotations: edited_widgets
                .filter(|widget| {
                    matches!(
                        widget.region.field_type,
                        FieldType::Text | FieldType::Select
                    )
                })
                .map(|widget| widget.annotation.clone())
                .collect(),
            source: None,
        }
    }

    pub(super) fn encode(
        &mut self,
        character: char,
        win_ansi: Option<u8>,
        update: &mut Update,
    ) -> Result<Glyph, Error> {
        if let Some(code) = win_ansi {
            return Ok(Glyph {
                resource: Resource::Helvetica,
                code: u16::from(code),
                actual_text: None,
                advance: f64::from(helvetica_win_ansi_width(code).unwrap_or(0.0)),
            });
        }
        if self.fallback.is_none()
            && let Some(data) = self.fallback_data.take()
        {
            let cmap = UnicodeMap::new(data.clone(), 0).map_err(|_| Error::MissingFormFont)?;
            let font = Font::new(data, 0).ok_or(Error::MissingFormFont)?;
            self.fallback = Some(Fallback {
                reference: None,
                font: CidFont::new(font),
                cmap,
            });
        }
        if let Some(fallback) = &mut self.fallback
            && let Some(glyph) = fallback.cmap.map(character)
        {
            let code = fallback.font.add_glyph(glyph);
            if code == 0 {
                return Err(Error::MissingFormGlyph);
            }
            let reference = match fallback.reference {
                Some(reference) => reference,
                None => *fallback.reference.insert(update.reserve()?),
            };
            let actual_text = match fallback.font.get_codepoints(code) {
                Some(text) => (!text.starts_with(character)).then_some(character),
                None => {
                    fallback
                        .font
                        .set_codepoints(code, character.to_string(), None);
                    None
                }
            };
            return Ok(Glyph {
                resource: Resource::Composite(reference),
                code,
                actual_text,
                advance: f64::from(fallback.font.pdf_advance(code).unwrap_or(0.0)),
            });
        }
        if self.source.is_none() {
            self.source = Some(source_glyphs(self.document, &self.edited_annotations)?);
        }
        if let Some(&glyph) = self.source.as_ref().and_then(|map| map.get(&character)) {
            return Ok(glyph);
        }
        Err(if self.fallback.is_none() {
            Error::MissingFormFont
        } else {
            Error::MissingFormGlyph
        })
    }

    pub(super) fn finish(self, update: &mut Update) -> Result<(), Error> {
        let Some(fallback) = self.fallback else {
            return Ok(());
        };
        let Some(font_ref) = fallback.reference else {
            return Ok(());
        };
        let (root, objects) = fallback
            .font
            .form_objects()
            .map_err(|_| Error::MissingFormGlyph)?;
        let mut references = BTreeMap::new();
        for id in objects.refs() {
            let reference = if id == root {
                font_ref
            } else {
                update.reserve()?
            };
            let number = i32::try_from(reference.obj_number).map_err(|_| Error::Limit)?;
            references.insert(id, Ref::new(number));
        }
        let rewritten = objects.renumber(|id| references.get(&id).copied().unwrap_or(id));
        let mut inserted = 0;
        for (reference, body) in rewritten.object_bodies() {
            update.insert(
                ObjRef {
                    obj_number: reference.get() as u32,
                    generation: 0,
                },
                body.to_vec(),
            )?;
            inserted += 1;
        }
        if inserted != references.len() {
            return Err(Error::InvalidPdf);
        }
        Ok(())
    }
}

fn appearance_fonts(annotation: &Dict) -> Option<Dict> {
    let appearance = annotation.get::<Dict>(b"AP")?;
    let normal = appearance.get::<Stream>(b"N").or_else(|| {
        let states = appearance.get::<Dict>(b"N")?;
        annotation
            .get::<Vec<u8>>(b"AS")
            .and_then(|state| states.get::<Stream>(&state))
            .or_else(|| states.get::<Stream>(b"Off"))
    })?;
    normal.dict().get::<Dict>(b"Resources")?.get(b"Font")
}

fn source_glyphs(
    document: &Document,
    edited_annotations: &[Dict],
) -> Result<FxHashMap<char, Glyph>, Error> {
    let index = document.indexed.xref();
    let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
    let default = catalog
        .get::<Dict>(b"AcroForm")
        .and_then(|form| form.get::<Dict>(b"DR"));
    let mut glyphs = FxHashMap::default();
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_FONT_WORK;
    let cache = FontCache::with_shared(document.font_programs.clone(), false);
    // A font installed in the host is no substitute for an embedded program
    // when the updated PDF is opened by another application.
    let embedded_only: FontResolverFn = Arc::new(|_| None);
    let default_fonts = default.and_then(|resources| resources.get::<Dict>(b"Font"));
    let page_fonts = document.indexed.pages().iter().filter_map(|page| {
        import_resources(page)
            .find_map(|(name, dictionary)| (name == b"Font").then_some(dictionary))
    });
    // Prefer fonts already used by the edited widgets. Only inspect the
    // selected normal appearance's own resources, without visiting XObjects.
    for fonts in edited_annotations
        .iter()
        .filter_map(appearance_fonts)
        .chain(default_fonts)
        .chain(page_fonts.cloned())
    {
        remaining = remaining
            .checked_sub(fonts.data().len())
            .ok_or(Error::Limit)?;
        for key in fonts.keys() {
            let Some(reference) = fonts.get_ref(key) else {
                continue;
            };
            if seen.len() >= MAX_SOURCE_FONTS {
                return Ok(glyphs);
            }
            if !seen.insert(reference) {
                continue;
            }
            let Some(font) = fonts.get::<Dict>(key) else {
                continue;
            };
            if !font.name_eq(b"Subtype", b"Type0") || !font.name_eq(b"Encoding", b"Identity-H") {
                continue;
            }
            let descriptor = font
                .get::<Array>(b"DescendantFonts")
                .and_then(|fonts| fonts.iter::<Dict>().next())
                .and_then(|font| font.get::<Dict>(b"FontDescriptor"));
            if !descriptor.is_some_and(|descriptor| {
                [b"FontFile2", b"FontFile3"]
                    .iter()
                    .any(|key| descriptor.get_ref(*key).is_some())
            }) {
                continue;
            }
            let Some(cmap) = font.get::<Stream>(b"ToUnicode") else {
                continue;
            };
            remaining = remaining
                .checked_sub(cmap.raw_data().len())
                .ok_or(Error::Limit)?;
            let Some(cmap) = cmap
                .decoded()
                .filter(|bytes| bytes.len() <= MAX_SOURCE_CMAP_BYTES)
            else {
                continue;
            };
            remaining = remaining.checked_sub(cmap.len()).ok_or(Error::Limit)?;
            let Some(cmap) = FormCMap::parse(&cmap, |name| (document.settings.cmap_resolver)(name))
            else {
                continue;
            };
            let id = ObjectIdentifier::new(reference.obj_number, reference.generation);
            let Some(dict) = document.pdf.xref().get::<InterpretedDict<'_>>(id) else {
                continue;
            };
            let Some(font) = cache.font(&dict, &embedded_only, &document.settings.cmap_resolver)
            else {
                continue;
            };
            for code in cmap.unicode_codes(u32::from(u16::MAX)) {
                remaining = remaining.checked_sub(32).ok_or(Error::Limit)?;
                let Some(BfString::Char(character)) = cmap.lookup_bf_string(code) else {
                    continue;
                };
                if glyphs.contains_key(&character) {
                    continue;
                }
                let glyph = font.map_code(code);
                if glyph != GlyphId::NOTDEF {
                    glyphs.insert(
                        character,
                        Glyph {
                            resource: Resource::Composite(reference),
                            code: code as u16,
                            actual_text: None,
                            advance: font.code_advance(code).x,
                        },
                    );
                }
            }
        }
    }
    Ok(glyphs)
}
