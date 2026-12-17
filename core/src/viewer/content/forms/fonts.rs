//! Font resources for appearances in a filled PDF revision.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::data::Data;
use crate::fonts::sfnt::{FontRef, Tag, UnicodeMap};
use crate::hash::FxHashMap;
use crate::interpreter::font::{BfString, FontCache, GlyphId};
use crate::interpreter::syntax::object::{Dict as InterpretedDict, ObjectIdentifier};
use crate::interpreter::{FontResolverFn, FormCMap, helvetica_win_ansi_width};
use crate::pdf::syntax::import_resources;
use crate::pdf::syntax::object::{Array, Dict, ObjRef, Stream};
use crate::pdf::text::{CidFont, Font};
use crate::pdf::writer::Ref;

use super::export::Update;
use super::shaped::{FontFiles, Request, Shape, Writer};
use super::{Document, Error, FieldType, Widget};

const MAX_SOURCE_FONTS: usize = 32;
const MAX_SOURCE_CMAP_BYTES: usize = 1024 * 1024;
const MAX_FONT_WORK: usize = 16 * 1024 * 1024;

pub(super) struct Fonts<'a> {
    document: &'a Document,
    fallback_data: Option<Data>,
    fallback: Option<Fallback>,
    /// Fonts of the application for characters without a glyph elsewhere.
    supplied: Vec<Data>,
    shaper: &'a mut dyn Shape,
    shaped: Option<Writer>,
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
        supplied: Vec<Data>,
        shaper: &'a mut dyn Shape,
        edited_widgets: impl Iterator<Item = &'w Widget>,
    ) -> Self {
        Self {
            document,
            fallback_data,
            fallback: None,
            supplied,
            shaper,
            shaped: None,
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
            && let Some(data) = self.fallback_data.clone()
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

    pub(super) fn has_supplied(&self) -> bool {
        !self.supplied.is_empty()
    }

    /// Writes text whose glyphs depend on each other.
    pub(super) fn write_shaped(
        &mut self,
        content: &mut String,
        request: &Request,
        origin: (f64, f64),
        rows: usize,
        update: &mut Update,
        resources: &mut BTreeSet<Resource>,
    ) -> Result<(), Error> {
        let writer = match &mut self.shaped {
            Some(writer) => writer,
            None => {
                let packaged = self.fallback_data.clone().ok_or(Error::MissingFormFont)?;
                let mut files = self.supplied.clone();
                complete_programs(self.document, &self.edited_annotations, &mut files)?;
                files.push(packaged);
                self.shaped.insert(Writer::new(FontFiles {
                    files,
                    supplied: self.supplied.len(),
                }))
            }
        };
        let mut lines = self.shaper.shape(&writer.fonts, request)?;
        lines.truncate(rows);
        writer.write(content, &lines, request, origin, update, resources)
    }

    pub(super) fn finish(self, update: &mut Update) -> Result<(), Error> {
        if let Some(Fallback {
            reference: Some(reference),
            font,
            ..
        }) = &self.fallback
        {
            embed(font, *reference, update)?;
        }
        match self.shaped {
            Some(writer) => writer.finish(update),
            None => Ok(()),
        }
    }
}

/// Adds the objects of `font` to the revision, its font dictionary as
/// `font_ref`.
pub(super) fn embed(font: &CidFont, font_ref: ObjRef, update: &mut Update) -> Result<(), Error> {
    let (root, objects) = font.form_objects().map_err(|_| Error::MissingFormGlyph)?;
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

/// Calls `visit` for the fonts of the edited widgets, the form and the pages,
/// each once, with the work that is left.
fn visit_fonts(
    document: &Document,
    edited_annotations: &[Dict],
    visit: &mut dyn FnMut(ObjRef, &Dict, &mut usize) -> Result<(), Error>,
) -> Result<(), Error> {
    let index = document.indexed.xref();
    let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
    let default = catalog
        .get::<Dict>(b"AcroForm")
        .and_then(|form| form.get::<Dict>(b"DR"));
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_FONT_WORK;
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
                return Ok(());
            }
            if seen.insert(reference)
                && let Some(font) = fonts.get::<Dict>(key)
            {
                visit(reference, &font, &mut remaining)?;
            }
        }
    }
    Ok(())
}

/// The descriptor of a simple font or of the descendant of a composite one.
fn font_descriptor(font: &Dict) -> Option<Dict> {
    match font.get::<Array>(b"DescendantFonts") {
        Some(fonts) => fonts.iter::<Dict>().next()?.get(b"FontDescriptor"),
        None => font.get(b"FontDescriptor"),
    }
}

/// Adds the font programs in the document that can shape new text.
fn complete_programs(
    document: &Document,
    edited_annotations: &[Dict],
    files: &mut Vec<Data>,
) -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    visit_fonts(document, edited_annotations, &mut |_, font, remaining| {
        let is_subset = font
            .get::<Vec<u8>>(b"BaseFont")
            .is_some_and(|name| name.get(6) == Some(&b'+'));
        let Some(descriptor) = font_descriptor(font).filter(|_| !is_subset) else {
            return Ok(());
        };
        for key in [&b"FontFile2"[..], b"FontFile3"] {
            let Some(program) = descriptor
                .get_ref(key)
                .filter(|reference| seen.insert(*reference))
                .and_then(|_| descriptor.get::<Stream>(key))
            else {
                continue;
            };
            *remaining = remaining
                .checked_sub(program.raw_data().len())
                .ok_or(Error::Limit)?;
            let Some(program) = program.decoded() else {
                continue;
            };
            *remaining = remaining.checked_sub(program.len()).ok_or(Error::Limit)?;
            let has_tables = FontRef::new(&program).is_ok_and(|font| {
                [b"cmap", b"GSUB"]
                    .into_iter()
                    .all(|tag| font.table_data(Tag::new(tag)).is_some())
            });
            if has_tables {
                files.push(program.into());
            }
        }
        Ok(())
    })
}

fn source_glyphs(
    document: &Document,
    edited_annotations: &[Dict],
) -> Result<FxHashMap<char, Glyph>, Error> {
    let mut glyphs = FxHashMap::default();
    let cache = FontCache::with_shared(document.font_programs.clone(), false);
    // A font installed in the host is no substitute for an embedded program
    // when the updated PDF is opened by another application.
    let embedded_only: FontResolverFn = Arc::new(|_| None);
    visit_fonts(
        document,
        edited_annotations,
        &mut |reference, font, remaining| {
            if !font.name_eq(b"Subtype", b"Type0") || !font.name_eq(b"Encoding", b"Identity-H") {
                return Ok(());
            }
            if !font_descriptor(font).is_some_and(|descriptor| {
                [b"FontFile2", b"FontFile3"]
                    .iter()
                    .any(|key| descriptor.get_ref(*key).is_some())
            }) {
                return Ok(());
            }
            let Some(cmap) = font.get::<Stream>(b"ToUnicode") else {
                return Ok(());
            };
            *remaining = remaining
                .checked_sub(cmap.raw_data().len())
                .ok_or(Error::Limit)?;
            let Some(cmap) = cmap
                .decoded()
                .filter(|bytes| bytes.len() <= MAX_SOURCE_CMAP_BYTES)
            else {
                return Ok(());
            };
            *remaining = remaining.checked_sub(cmap.len()).ok_or(Error::Limit)?;
            let Some(cmap) = FormCMap::parse(&cmap, |name| (document.settings.cmap_resolver)(name))
            else {
                return Ok(());
            };
            let id = ObjectIdentifier::new(reference.obj_number, reference.generation);
            let Some(dict) = document.pdf.xref().get::<InterpretedDict<'_>>(id) else {
                return Ok(());
            };
            let Some(font) = cache.font(&dict, &embedded_only, &document.settings.cmap_resolver)
            else {
                return Ok(());
            };
            for code in cmap.unicode_codes(u32::from(u16::MAX)) {
                *remaining = remaining.checked_sub(32).ok_or(Error::Limit)?;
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
            Ok(())
        },
    )?;
    Ok(glyphs)
}
