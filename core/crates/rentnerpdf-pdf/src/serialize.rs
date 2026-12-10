//! The serializer: object allocation, de-duplication and the assembly of the file.
//!
//! Drawing code registers the objects it needs with [`Serializer::register`]. An object that
//! implements [`Cacheable`] is written once: its content hash decides whether a request
//! gets a new reference or the one of an equal object registered before. Objects are
//! written into the chunk of their [`Section`]; [`Serializer::finish`] visits the sections in a
//! fixed order, numbers the objects in that order and writes the cross-reference table through
//! `writer::Pdf`.
//!
//! Fonts are not cached by content: drawing a glyph run registers the font with
//! `Serializer::register_font_container`, which keeps the glyphs that the document uses, and
//! `Serializer::finish` writes the CID and Type 3 fonts into `Section::Fonts` and
//! `Section::FontStreams` after the pages, because the glyphs are only known then. The
//! reference of a font object (`register_font_identifier`) is allocated when a content stream
//! first uses the font.
//!
//! EXTENSION (stage 6): fill [`CatalogParts`] (`Serializer::catalog`) before `finish`:
//! `lang`, `title`, `outline`, `forms`, `struct_tree_root`, `names` and `document_info`. The
//! sections `Outline`, `Forms`, `StructTreeRoot`, `StructElements`, `Annotations`, `Fields`,
//! `Destinations` and `EmbeddedFiles` are written to the file in their place. XMP metadata goes
//! to `CatalogParts::metadata`, called with the conforming validators after validation is
//! sealed. Annotations are attached to pages with `Page::add_annotation_writer`, struct
//! parents with `Serializer::register_struct_parent`.

// A font is hashed and compared by its immutable information; only its cache of the last subset
// is behind a lock.
#![allow(clippy::mutable_key_type)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;
use std::sync::Arc;

use crate::color::rgb;
use crate::configure::{Configuration, PdfVersion, ValidationError, ValidationReport, Validators};
use crate::embed::EmbeddedPdfs;
use crate::error::{Error, LimitError, Result};
use crate::hash::{SipHashable, stable_hash_base64};
use crate::icc::IccProfile;
use crate::page::{InternalPage, PageInfo, PageLabelContainer};
use crate::surface::{Location, Surface};
use crate::text::{Font, FontContainer, FontIdentifier, GlyphId};
use crate::writer::{Chunk, Finish, Limits, Name, Pdf, Ref, Settings, TextStr};

const STR_LEN: usize = 32767;
const NAME_LEN: usize = 127;
const DICT_LEN: usize = 4095;
const ARRAY_LEN: usize = 8191;
const MAX_FLOAT: f32 = 32767.0;
const MAX_OBJECTS: i32 = 8_388_607;

/// Settings of the output.
#[derive(Clone, Debug)]
pub struct SerializeSettings {
    /// Whether to write the file so that it is easy to read, at the cost of its size.
    pub pretty: bool,
    /// Whether to compress content streams.
    pub compress_content_streams: bool,
    /// Whether colours are written device-independent (`ICCBased`). Validators that require
    /// this override a `false`.
    pub no_device_cs: bool,
    /// Whether the file consists of ASCII characters only (as far as the standards allow).
    pub ascii_compatible: bool,
    /// Whether to write XMP metadata.
    pub xmp_metadata: bool,
    /// The ICC profile for CMYK colours. Required for CMYK when `no_device_cs` is set.
    pub cmyk_profile: Option<IccProfile<4>>,
    /// The PDF version and validators.
    pub configuration: Configuration,
    /// Whether to write tagging structures.
    pub enable_tagging: bool,
    /// Draws an SVG glyph of a font (the `SVG` table). The function gets the SVG document of
    /// the glyph, the colour of the text, the glyph, the size of the em square and the surface
    /// to draw on, and returns `None` if it cannot draw the glyph. The default does not draw
    /// SVG glyphs; a glyph without another representation is then drawn from its outline, if
    /// it has one.
    pub render_svg_glyph_fn: RenderSvgGlyphFn,
}

/// Draws an SVG glyph; see `SerializeSettings::render_svg_glyph_fn`.
pub type RenderSvgGlyphFn =
    fn(&[u8], rgb::Color, GlyphId, (f32, f32), &mut Surface<'_>) -> Option<()>;

impl Default for SerializeSettings {
    fn default() -> Self {
        Self {
            pretty: false,
            compress_content_streams: true,
            no_device_cs: false,
            ascii_compatible: false,
            xmp_metadata: true,
            cmyk_profile: None,
            configuration: Configuration::default(),
            enable_tagging: true,
            render_svg_glyph_fn: |_, _, _, _, _| None,
        }
    }
}

impl SerializeSettings {
    /// The PDF version of the configuration.
    pub fn pdf_version(&self) -> PdfVersion {
        self.configuration.version()
    }

    /// The validators of the configuration.
    pub fn validators(&self) -> Validators {
        self.configuration.validators()
    }
}

/// The index of the container of each font in `Serializer::fonts`.
#[derive(Default)]
struct FontIndex(HashMap<Font, usize>);

impl FontIndex {
    fn get(&self, font: &Font) -> Option<usize> {
        self.0.get(font).copied()
    }

    fn insert(&mut self, font: Font, index: usize) {
        self.0.insert(font, index);
    }
}

/// The parts of the file, in the order they are written.
// The sections of later stages (outlines, forms, tags) are written by those stages.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Section {
    PageTree,
    Outline,
    Forms,
    PageLabelTree,
    DestinationProfiles,
    StructTreeRoot,
    StructElements,
    PageLabels,
    Annotations,
    Fields,
    ColorSpaces,
    Destinations,
    ExtGStates,
    ResourceDictionaries,
    Masks,
    Fonts,
    ShadingFunctions,
    Patterns,
    Pages,
    EmbeddedFiles,
    // The embedded PDFs are written here.
    FontStreams,
    ShadingFunctionStreams,
    PatternStreams,
    PageStreams,
    EmbeddedFileStreams,
    IccProfiles,
    XObjects,
    Images,
}

impl Section {
    const COUNT: usize = Self::Images as usize + 1;
    /// The sections before the embedded PDFs.
    const BEFORE_EMBEDDED: usize = Self::EmbeddedFiles as usize + 1;
}

/// An object that is written once however often it is registered.
pub(crate) trait Cacheable: Hash + Sized + 'static {
    /// Writes the object with the given reference.
    fn serialize(self, ser: &mut Serializer, root: Ref);
}

/// Writes the Info dictionary; it gets the next free reference.
pub(crate) type InfoWriter = Box<dyn FnOnce(&mut Ref, &mut Pdf)>;
/// Writes the XMP stream.
pub(crate) type MetadataWriter = Box<dyn FnOnce(&mut Pdf, Ref, &str, Validators)>;

/// What the catalog needs from later stages.
#[derive(Default)]
pub(crate) struct CatalogParts {
    /// The document language, written as `/Lang`.
    pub(crate) lang: Option<String>,
    /// Whether the document has a title (checked by PDF/UA).
    pub(crate) has_title: bool,
    /// Sets `/DisplayDocTitle` in the viewer preferences.
    pub(crate) display_doc_title: bool,
    /// The outline root, an object in `Section::Outline`.
    pub(crate) outline: Option<Ref>,
    /// The AcroForm dictionary, an object in `Section::Forms`.
    pub(crate) forms: Option<Ref>,
    /// The structure tree root, an object in `Section::StructTreeRoot`.
    pub(crate) struct_tree_root: Option<Ref>,
    /// Overrides the first half of the file ID (see `stable_hash_base64`).
    pub(crate) document_id: Option<String>,
    /// Writes the Info dictionary and returns nothing; called with the next free reference.
    pub(crate) document_info: Option<InfoWriter>,
    /// Writes the XMP stream with the given reference, the instance ID and the validators
    /// the file conforms with.
    pub(crate) metadata: Option<MetadataWriter>,
}

/// The state while a document is built and written.
pub(crate) struct Serializer {
    pub(crate) settings: Arc<SerializeSettings>,
    pub(crate) chunk_settings: Settings,
    next_ref: Ref,
    pub(crate) page_tree_ref: Ref,
    cache: HashMap<u128, Ref>,
    chunks: Vec<Chunk>,
    errors: ValidationReport,
    limits: Limits,
    /// The location of the drawing operation, which validation errors report.
    pub(crate) location: Option<Location>,
    pub(crate) pages: Vec<InternalPage>,
    pub(crate) page_infos: Vec<PageInfo>,
    pub(crate) embedded: EmbeddedPdfs,
    /// Errors of embedded pages, which are reported before image errors.
    pub(crate) embed_errors: Vec<Error>,
    /// Errors of images, in the order the images were drawn.
    pub(crate) image_errors: Vec<Error>,
    pub(crate) defer_page_compression: bool,
    first_pending_page: usize,
    /// The PDF fonts of the fonts that were drawn with, in the order they were first used.
    fonts: Vec<Rc<RefCell<FontContainer>>>,
    font_index: FontIndex,
    /// The references of the font objects, allocated when a content stream first uses them.
    font_refs: HashMap<FontIdentifier, Ref>,
    pub(crate) catalog: CatalogParts,
    /// The entries of the parent tree, numbered in registration order (stage 6 writes them).
    #[allow(dead_code)]
    pub(crate) struct_parents: Vec<StructParent>,
}

impl Serializer {
    pub(crate) fn new(mut settings: SerializeSettings) -> Self {
        if settings.validators().requires_no_device_cs() {
            settings.no_device_cs = true;
        }
        let chunk_settings = Settings {
            pretty: settings.pretty,
        };
        let mut next_ref = Ref::new(1);
        let page_tree_ref = next_ref.bump();
        Self {
            settings: Arc::new(settings),
            chunk_settings,
            next_ref,
            page_tree_ref,
            cache: HashMap::new(),
            chunks: (0..Section::COUNT)
                .map(|_| Chunk::with_settings(chunk_settings))
                .collect(),
            errors: Vec::new(),
            limits: Limits::new(),
            location: None,
            pages: Vec::new(),
            page_infos: Vec::new(),
            embedded: EmbeddedPdfs::default(),
            embed_errors: Vec::new(),
            image_errors: Vec::new(),
            defer_page_compression: false,
            first_pending_page: 0,
            fonts: Vec::new(),
            font_index: FontIndex::default(),
            font_refs: HashMap::new(),
            catalog: CatalogParts::default(),
            struct_parents: Vec::new(),
        }
    }

    /// A new, unused reference.
    pub(crate) fn new_ref(&mut self) -> Ref {
        self.next_ref.bump()
    }

    /// An empty chunk with the settings of the document.
    pub(crate) fn new_chunk(&self) -> Chunk {
        Chunk::with_settings(self.chunk_settings)
    }

    /// The chunk that objects of a section are written to.
    pub(crate) fn chunk(&mut self, section: Section) -> &mut Chunk {
        let index = section as usize;
        // The chunks cover every section by construction.
        if index >= self.chunks.len() {
            let missing = index + 1 - self.chunks.len();
            for _ in 0..missing {
                self.chunks.push(Chunk::with_settings(self.chunk_settings));
            }
        }
        &mut self.chunks[index]
    }

    /// Writes `object` unless an equal one was registered before; returns its reference.
    pub(crate) fn register<T: Cacheable>(&mut self, object: T) -> Ref {
        let hash = object.sip_hash();
        if let Some(existing) = self.cache.get(&hash) {
            return *existing;
        }
        let root = self.new_ref();
        object.serialize(self, root);
        self.cache.insert(hash, root);
        root
    }

    /// The PDF fonts of a font in this document.
    pub(crate) fn register_font_container(&mut self, font: &Font) -> Rc<RefCell<FontContainer>> {
        if let Some(index) = self.font_index.get(font) {
            return Rc::clone(&self.fonts[index]);
        }
        let container = Rc::new(RefCell::new(FontContainer::new(font.clone())));
        self.font_index.insert(font.clone(), self.fonts.len());
        self.fonts.push(Rc::clone(&container));
        container
    }

    /// The reference of the object of a PDF font. It is the same for all requests.
    pub(crate) fn register_font_identifier(&mut self, identifier: FontIdentifier) -> Ref {
        if let Some(reference) = self.font_refs.get(&identifier) {
            return *reference;
        }
        let reference = self.new_ref();
        self.font_refs.insert(identifier, reference);
        reference
    }

    /// Writes the CID and Type 3 fonts of the fonts that were drawn with. An unreadable font
    /// fails the document.
    fn serialize_fonts(&mut self) -> Result<()> {
        for container in std::mem::take(&mut self.fonts) {
            let container = container.borrow();
            for font in container.type3_mapper().fonts() {
                let reference = self.register_font_identifier(font.identifier());
                font.serialize(self, reference);
            }
            let cid_font = container.cid_font();
            if !cid_font.is_empty() {
                let reference = self.register_font_identifier(cid_font.identifier());
                cid_font.serialize(self, reference)?;
            }
        }
        Ok(())
    }

    /// Records a violation of a standard if one of the active validators prohibits it.
    pub(crate) fn register_validation_error(&mut self, error: ValidationError) {
        if let Some(validators) = self.settings.validators().prohibits(&error) {
            self.errors.push((error, validators));
        }
    }

    pub(crate) fn register_limits(&mut self, limits: &Limits) {
        self.limits.merge(limits);
    }

    /// The validators that no registered error violates; no error may be registered after
    /// this.
    fn conforming_validators(&self) -> Validators {
        let mut conforming = self.settings.validators();
        for (_, validators) in &self.errors {
            conforming.remove(*validators);
        }
        conforming
    }

    fn check_validator_limits(&mut self, next_ref: Ref) {
        if next_ref.get() > MAX_OBJECTS {
            self.register_validation_error(ValidationError::TooManyIndirectObjects);
        }
        if self.limits.str_len() > STR_LEN {
            self.register_validation_error(ValidationError::TooLongString);
        }
        if self.limits.name_len() > NAME_LEN {
            self.register_validation_error(ValidationError::TooLongName);
        }
        if self.limits.real() > MAX_FLOAT {
            self.register_validation_error(ValidationError::TooLargeFloat);
        }
        if self.limits.array_len() > ARRAY_LEN {
            self.register_validation_error(ValidationError::TooLongArray);
        }
        if self.limits.dict_entries() > DICT_LEN {
            self.register_validation_error(ValidationError::TooLongDictionary);
        }
    }

    fn check_version_limits(&self) -> Option<LimitError> {
        if self.settings.pdf_version() != PdfVersion::Pdf14 {
            return None;
        }
        if self.limits.real() > MAX_FLOAT {
            return Some(LimitError::TooLargeFloat);
        }
        if self.limits.array_len() > ARRAY_LEN {
            return Some(LimitError::TooLongArray);
        }
        if self.limits.dict_entries() > DICT_LEN {
            return Some(LimitError::TooLongDictionary);
        }
        None
    }

    /// Compresses the content streams of the pages that were not compressed yet.
    pub(crate) fn compress_pending_pages(
        &mut self,
        compress_batch: impl FnOnce(&[&[u8]]) -> Vec<Vec<u8>>,
    ) {
        let total = self.pages.len();
        let start = self.first_pending_page.min(total);
        self.first_pending_page = total;
        let pending: Vec<usize> = (start..total)
            .filter(|&index| self.pages[index].is_pending())
            .collect();
        if pending.is_empty() {
            return;
        }
        let slices: Vec<&[u8]> = pending
            .iter()
            .filter_map(|&index| self.pages[index].pending_bytes())
            .collect();
        let compressed = compress_batch(&slices);
        if compressed.len() != pending.len() {
            // A batch function that returns the wrong number of streams is a caller bug;
            // the pages stay pending and are compressed when the file is written.
            return;
        }
        let mut chunk_pages = std::mem::take(&mut self.pages);
        for (index, deflated) in pending.into_iter().zip(compressed) {
            chunk_pages[index].finish_with_deflated(deflated, self);
        }
        self.pages = chunk_pages;
    }

    /// Writes the output intent for PDF/A.
    fn serialize_destination_profiles(&mut self) -> Option<Ref> {
        let subtype = self.settings.validators().output_intent()?;
        let root = self.new_ref();
        let intent = self.new_ref();
        let profile = self.settings.pdf_version().rgb_icc();
        let info = format!(
            "sRGB v{}.{}",
            profile.metadata().major,
            profile.metadata().minor
        );
        let profile_ref = self.register(profile);
        let mut chunk = self.new_chunk();
        let mut output_intent = chunk
            .indirect(intent)
            .start::<crate::writer::writers::OutputIntent>();
        output_intent
            .dest_output_profile(profile_ref)
            .subtype(subtype)
            .output_condition_identifier(TextStr("Custom"))
            .output_condition(TextStr("sRGB"))
            .registry_name(TextStr(""))
            .info(TextStr(&info));
        output_intent.finish();
        let mut array = chunk.indirect(root).array();
        array.item(intent);
        array.finish();
        self.chunk(Section::DestinationProfiles).extend(&chunk);
        Some(root)
    }

    fn serialize_page_label_tree(&mut self) -> Option<Ref> {
        let labels: Vec<_> = self
            .page_infos
            .iter()
            .map(|page| page.page_label.clone())
            .collect();
        let container = PageLabelContainer::new(&labels)?;
        let root = self.new_ref();
        container.serialize(self, root);
        Some(root)
    }

    fn serialize_pages(&mut self) {
        let pages = std::mem::take(&mut self.pages);
        for page in pages {
            page.serialize(self);
        }
    }

    fn serialize_page_tree(&mut self) {
        let root = self.page_tree_ref;
        let kids: Vec<Ref> = self.page_infos.iter().map(|info| info.reference).collect();
        let count = i32::try_from(kids.len()).unwrap_or(i32::MAX);
        let mut chunk = self.new_chunk();
        chunk.pages(root).count(count).kids(kids);
        self.chunk(Section::PageTree).extend(&chunk);
    }

    /// Finishes the document. With `relaxed`, validation errors do not fail the call.
    pub(crate) fn finish(mut self, relaxed: bool) -> Result<(Vec<u8>, ValidationReport)> {
        let output_intents = self.serialize_destination_profiles();
        let page_labels = self.serialize_page_label_tree();
        if self.catalog.outline.is_none() {
            self.register_validation_error(ValidationError::MissingDocumentOutline);
        }
        self.serialize_pages();
        self.serialize_page_tree();
        // STAGE 6: serialize the forms here; they register the fonts of their `/DA` strings.
        self.serialize_fonts()?;
        // STAGE 6: serialize the destinations, the tag tree and the XMP schema here.
        let embedded = std::mem::take(&mut self.embedded).serialize(&mut self);
        // STAGE 6: the tag tree is serialized here; without one the document is untagged.
        if self.catalog.struct_tree_root.is_none() {
            self.register_validation_error(ValidationError::MissingTagging);
        }

        let pdf = self.assemble(embedded, output_intents, page_labels);
        let version_limit = self.check_version_limits();
        let mut errors = std::mem::take(&mut self.errors);
        // A pair is reported once.
        let mut seen = Vec::new();
        errors.retain(|error| {
            if seen.contains(error) {
                false
            } else {
                seen.push(error.clone());
                true
            }
        });
        if let Some(error) = self.embed_errors.into_iter().next() {
            return Err(error);
        }
        if let Some(error) = self.image_errors.into_iter().next() {
            return Err(error);
        }
        if !relaxed && !errors.is_empty() {
            return Err(Error::Validation(errors));
        }
        if let Some(error) = version_limit {
            return Err(Error::Limit(error));
        }
        Ok((pdf, errors))
    }

    /// Numbers all objects in file order and writes the file.
    fn assemble(
        &mut self,
        embedded: Vec<Chunk>,
        output_intents: Option<Ref>,
        page_labels: Option<Ref>,
    ) -> Vec<u8> {
        let chunks = std::mem::take(&mut self.chunks);
        let (before, after) = chunks.split_at(Section::BEFORE_EMBEDDED.min(chunks.len()));
        let ordered: Vec<&Chunk> = before.iter().chain(&embedded).chain(after).collect();

        let mut remapper: HashMap<Ref, Ref> = HashMap::new();
        let mut next = Ref::new(1);
        let mut chunks_len = 0;
        for chunk in &ordered {
            for object in chunk.refs() {
                remapper.insert(object, next.bump());
            }
            chunks_len += chunk.len();
        }
        let map = |old: Ref| remapper.get(&old).copied().unwrap_or(old);

        let capacity = chunks_len + chunks_len / 10 + 200;
        let mut pdf = Pdf::with_settings_and_capacity(self.chunk_settings, capacity);
        self.settings.pdf_version().set_version(&mut pdf);
        if self.settings.ascii_compatible && !self.settings.validators().requires_binary_header() {
            pdf.set_binary_marker(b"AAAA");
        }
        for chunk in &ordered {
            chunk.renumber_into(&mut pdf, map);
        }

        if !self.catalog.has_title {
            self.register_validation_error(ValidationError::NoDocumentTitle);
        }
        if let Some(info) = self.catalog.document_info.take() {
            info(&mut next, &mut pdf);
        }

        let instance_id = stable_hash_base64(pdf.as_bytes());
        let document_id = self
            .catalog
            .document_id
            .clone()
            .unwrap_or_else(|| instance_id.clone());
        pdf.set_file_id((
            document_id.as_bytes().to_vec(),
            instance_id.as_bytes().to_vec(),
        ));

        let metadata_ref = self.catalog.metadata.is_some().then(|| next.bump());
        let catalog_ref = next.bump();
        let validators = self.settings.validators();
        let version = self.settings.pdf_version();
        let mut catalog = pdf.catalog(catalog_ref);
        catalog.pages(map(self.page_tree_ref));
        if let Some(metadata) = metadata_ref {
            catalog.metadata(metadata);
        }
        if let Some(forms) = self.catalog.forms {
            catalog.pair(Name(b"AcroForm"), map(forms));
        }
        if let Some(labels) = page_labels {
            catalog.pair(Name(b"PageLabels"), map(labels));
        }
        if let Some(intents) = output_intents {
            catalog.pair(Name(b"OutputIntents"), map(intents));
        }
        match &self.catalog.lang {
            Some(lang) => {
                catalog.lang(TextStr(lang));
            }
            None => self.errors_push(ValidationError::NoDocumentLanguage),
        }
        if let Some(root) = self.catalog.struct_tree_root {
            catalog.pair(Name(b"StructTreeRoot"), map(root));
            let mut mark_info = catalog.mark_info();
            mark_info.marked(true);
            if version >= PdfVersion::Pdf16 && version < PdfVersion::Pdf20 {
                // Required by PDF/UA.
                mark_info.suspects(false);
            }
            mark_info.finish();
        }
        if validators.requires_display_doc_title() || self.catalog.display_doc_title {
            catalog.viewer_preferences().display_doc_title(true);
        }
        if let Some(outline) = self.catalog.outline {
            catalog.outlines(map(outline));
        }
        catalog.finish();

        // STAGE 6: the associated files (`/AF`) and the name trees go into the catalog above.
        let conforming = self.seal_validation(pdf.limits().clone(), next);
        if let (Some(reference), Some(write)) = (metadata_ref, self.catalog.metadata.take()) {
            write(&mut pdf, reference, &instance_id, conforming);
        }
        pdf.finish()
    }

    fn errors_push(&mut self, error: ValidationError) {
        self.register_validation_error(error);
    }

    /// Checks the implementation limits and returns the conforming validators.
    fn seal_validation(&mut self, limits: Limits, next_ref: Ref) -> Validators {
        self.register_limits(&limits);
        self.check_validator_limits(next_ref);
        self.conforming_validators()
    }
}

/// What a `/StructParents` number refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum StructParent {
    /// A page with the given number of marked-content sequences.
    Page { index: usize, mcids: u32 },
    /// A form XObject with the given number of marked-content sequences.
    XObject { object: Ref, mcids: u32 },
}

impl Serializer {
    /// Numbers the parent-tree entry of a form XObject that holds marked content. Returns
    /// `None` if tagging is disabled.
    pub(crate) fn register_xobject_struct_parent(
        &mut self,
        mcids: u32,
        object: Ref,
    ) -> Option<i32> {
        self.register_struct_parent(StructParent::XObject { object, mcids })
    }

    /// Numbers a parent-tree entry; the number is written as `/StructParents`. Returns `None`
    /// if tagging is disabled.
    pub(crate) fn register_struct_parent(&mut self, parent: StructParent) -> Option<i32> {
        if !self.settings.enable_tagging {
            return None;
        }
        let number = i32::try_from(self.struct_parents.len()).ok()?;
        self.struct_parents.push(parent);
        Some(number)
    }
}
