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
//! The tag tree, the outline, the form fields, the destinations, the embedded files and the
//! metadata are kept until the document is finished: `Serializer::finish` writes them after
//! the pages, because they refer to pages, annotations and fonts, and `assemble` writes the
//! catalog.

// A font is hashed and compared by its immutable information; only its cache of the last subset
// is behind a lock.
#![allow(clippy::mutable_key_type)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::num::NonZeroU16;
use std::rc::Rc;
use std::sync::Arc;

use crate::fonts::sfnt::GlyphId;
use crate::hash::{SipHashable, stable_hash_base64};
use crate::pdf::color::rgb;
use crate::pdf::configure::{
    Configuration, PdfVersion, ValidationError, ValidationReport, Validators,
};
use crate::pdf::destination::XyzDestination;
use crate::pdf::embed::{AssociationKind, EmbeddedFile, MimeType};
use crate::pdf::embedded_pdf::EmbeddedPdfs;
use crate::pdf::error::{Error, LimitError, Result};
use crate::pdf::form::FieldTree;
use crate::pdf::icc::IccProfile;
use crate::pdf::metadata::Metadata;
use crate::pdf::metadata::writer::{Namespace, XmpWriter};
use crate::pdf::outline::Outline;
use crate::pdf::page::{InternalPage, PageInfo, PageLabelContainer};
use crate::pdf::surface::{Location, Surface};
use crate::pdf::tagging::{StructParent, TagTree};
use crate::pdf::text::{Font, FontContainer, FontIdentifier, StandardFont};
use crate::pdf::writer::{Chunk, Finish, Limits, Name, Pdf, Ref, Settings, Str, TextStr};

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

    /// Whether the document has the `/AF` key for associated files.
    pub(crate) fn supports_associated_files(&self) -> bool {
        self.configuration.version().specifies_associated_files()
            || self.configuration.validators().specifies_associated_files()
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

/// The objects of the catalog that are written before it.
struct CatalogParts {
    output_intents: Option<Ref>,
    page_labels: Option<Ref>,
    outline: Option<Ref>,
    forms: Option<Ref>,
    xmp_schema: Option<Ref>,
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
    /// The standard fonts that form fields use.
    standard_font_refs: HashMap<StandardFont, Ref>,
    pub(crate) metadata: Option<Metadata>,
    pub(crate) outline: Option<Outline>,
    pub(crate) field_tree: Option<FieldTree>,
    pub(crate) tag_tree: Option<TagTree>,
    /// The destinations with a name and the object of their position.
    pub(crate) named_destinations: HashMap<Arc<String>, (Ref, XyzDestination)>,
    /// The positions that are written when the pages are known.
    pub(crate) xyz_destinations: Vec<(Ref, XyzDestination)>,
    /// The file specifications of the embedded files by path.
    pub(crate) embedded_files: BTreeMap<String, Ref>,
    /// The entries of the parent tree, numbered in registration order.
    pub(crate) struct_parents: Vec<StructParent>,
    /// The form XObjects that hold tagged content, by the number of their content tag.
    pub(crate) xobject_tag_refs: HashMap<u32, Ref>,
    /// The next number of a content tag of a form XObject.
    next_xobject_tag: u32,
    /// The headings of a level that PDF 1.7 does not have, for the role map.
    pub(crate) custom_heading_roles: BTreeSet<NonZeroU16>,
    /// The object of the PDF 2.0 standard structure namespace.
    pub(crate) ssn_ref: Ref,
    /// The object of the namespace of the elements this crate adds in PDF 2.0.
    pub(crate) custom_ns_ref: Ref,
    /// The first misuse of the API, which fails the document.
    misuse: Option<&'static str>,
    /// The structure tree root, once the tag tree is written.
    pub(crate) struct_tree_root: Option<Ref>,
}

impl Serializer {
    pub(crate) fn new(mut settings: SerializeSettings) -> Self {
        // Override flags as the validators require.
        settings.no_device_cs |= settings.validators().requires_no_device_cs();
        settings.enable_tagging |= settings.validators().requires_tagging();
        settings.xmp_metadata |= settings.validators().requires_xmp_metadata();
        let chunk_settings = Settings {
            pretty: settings.pretty,
        };
        let mut next_ref = Ref::new(1);
        let page_tree_ref = next_ref.bump();
        let ssn_ref = next_ref.bump();
        let custom_ns_ref = next_ref.bump();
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
            standard_font_refs: HashMap::new(),
            metadata: None,
            outline: None,
            field_tree: None,
            tag_tree: None,
            named_destinations: HashMap::new(),
            xyz_destinations: Vec::new(),
            embedded_files: BTreeMap::new(),
            struct_parents: Vec::new(),
            xobject_tag_refs: HashMap::new(),
            next_xobject_tag: 0,
            custom_heading_roles: BTreeSet::new(),
            ssn_ref,
            custom_ns_ref,
            misuse: None,
            struct_tree_root: None,
        }
    }

    /// Records that the API was used wrongly; the document fails when it is finished.
    pub(crate) fn report_misuse(&mut self, message: &'static str) {
        self.misuse.get_or_insert(message);
    }

    /// A new number for the content tag of a form XObject.
    pub(crate) fn new_xobject_tag(&mut self) -> u32 {
        let tag = self.next_xobject_tag;
        self.next_xobject_tag += 1;
        tag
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

    /// The reference of the object of a standard font. It is the same for all requests.
    pub(crate) fn register_standard_font(&mut self, font: StandardFont) -> Ref {
        if let Some(reference) = self.standard_font_refs.get(&font) {
            return *reference;
        }
        let reference = self.new_ref();
        self.standard_font_refs.insert(font, reference);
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
        for font in StandardFont::ALL {
            let Some(&reference) = self.standard_font_refs.get(&font) else {
                continue;
            };
            // PDF 2.0 dropped the standard fonts, which a file need not embed.
            if self.settings.pdf_version() >= PdfVersion::Pdf20 {
                return Err(Error::StandardFont(font));
            }
            let mut chunk = self.new_chunk();
            let mut writer = chunk.type1_font(reference);
            writer.base_font(Name(font.base_font().as_bytes()));
            if let Some(encoding) = font.encoding() {
                writer.encoding_predefined(Name(encoding.as_bytes()));
            }
            writer.finish();
            self.chunk(Section::Fonts).extend(&chunk);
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
            return Some(LimitError::FloatRange);
        }
        if self.limits.array_len() > ARRAY_LEN {
            return Some(LimitError::ArrayLength);
        }
        if self.limits.dict_entries() > DICT_LEN {
            return Some(LimitError::DictionarySize);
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
            .start::<crate::pdf::writer::writers::OutputIntent>();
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

    fn serialize_pages(&mut self) -> Result<()> {
        let pages = std::mem::take(&mut self.pages);
        for page in pages {
            page.serialize(self)?;
        }
        Ok(())
    }

    fn serialize_outline(&mut self) -> Option<Ref> {
        match self.outline.take() {
            Some(outline) => {
                let root = self.new_ref();
                outline.serialize(self, root);
                Some(root)
            }
            None => {
                self.register_validation_error(ValidationError::MissingDocumentOutline);
                None
            }
        }
    }

    /// Writes the RELAX NG schema of the custom XMP properties as an associated file if the
    /// validators recommend it.
    fn serialize_xmp_schema(&mut self) -> Option<Ref> {
        const PATH: &str = "xmp-metadata.rng";
        let metadata = self.metadata.as_ref()?;
        if !self.settings.validators().recommends_xmp_relax_ng_schema()
            || metadata.custom_xmp_properties.is_empty()
            // The schema is only recommended, so a file that the user embedded under the same
            // name takes precedence.
            || self.embedded_files.contains_key(PATH)
        {
            return None;
        }
        let file = EmbeddedFile {
            path: PATH.to_string(),
            mime_type: MimeType::new("application/xml"),
            description: Some("RELAX NG schema of the XMP metadata".to_string()),
            association_kind: AssociationKind::Schema,
            data: metadata.relax_ng_schema().into_bytes().into(),
            modification_date: metadata.creation_date,
            compress: None,
            location: None,
        };
        self.embed_file(file);
        self.embedded_files.get(PATH).copied()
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
        // The order matters where an object is taken out of the serializer: nothing that is
        // written afterwards may depend on it.
        let output_intents = self.serialize_destination_profiles();
        let page_labels = self.serialize_page_label_tree();
        let outline = self.serialize_outline();
        self.serialize_pages()?;
        self.serialize_page_tree();
        // The forms register the fonts of their default appearances, so the fonts follow.
        let forms = self.serialize_forms();
        self.serialize_fonts()?;
        let embedded = std::mem::take(&mut self.embedded).serialize(&mut self);
        self.serialize_xyz_destinations();
        // The tags are written after the pages, because writing the pages decides the objects
        // of the annotations that the parent tree refers to.
        self.serialize_tag_tree()?;
        let xmp_schema = self.serialize_xmp_schema();

        let parts = CatalogParts {
            output_intents,
            page_labels,
            outline,
            forms,
            xmp_schema,
        };
        let pdf = self.assemble(embedded, parts)?;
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
        if let Some(message) = self.misuse {
            return Err(Error::Usage(message));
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
    fn assemble(&mut self, embedded: Vec<Chunk>, parts: CatalogParts) -> Result<Vec<u8>> {
        let chunks = std::mem::take(&mut self.chunks);
        let (before, after) = chunks.split_at(Section::BEFORE_EMBEDDED.min(chunks.len()));
        let ordered: Vec<&Chunk> = before.iter().chain(&embedded).chain(after).collect();

        let initial_len = usize::try_from(self.next_ref.get()).unwrap_or(0).max(1);
        let mut remapper: Vec<Option<Ref>> = vec![None; initial_len];
        let mut next = Ref::new(1);
        let mut chunks_len = 0;
        for chunk in &ordered {
            for object in chunk.refs() {
                let index = usize::try_from(object.get()).unwrap_or(0);
                if index >= remapper.len() {
                    remapper.resize(index + 1, None);
                }
                remapper[index] = Some(next.bump());
            }
            chunks_len += chunk.len();
        }
        let map = |old: Ref| {
            usize::try_from(old.get())
                .ok()
                .and_then(|index| remapper.get(index).copied().flatten())
                .unwrap_or(old)
        };

        let capacity = chunks_len + chunks_len / 10 + 200;
        let mut pdf = Pdf::with_settings_and_capacity(self.chunk_settings, capacity);
        let settings = Arc::clone(&self.settings);
        let version = settings.pdf_version();
        version.set_version(&mut pdf);
        if settings.ascii_compatible && !settings.validators().requires_binary_header() {
            pdf.set_binary_marker(b"AAAA");
        }
        for chunk in &ordered {
            chunk.renumber_into(&mut pdf, map);
        }

        let metadata = self.metadata.take();
        if metadata
            .as_ref()
            .is_none_or(|metadata| metadata.title.is_none())
        {
            self.register_validation_error(ValidationError::NoDocumentTitle);
        }
        if let Some(metadata) = &metadata {
            metadata.serialize_document_info(&mut next, &mut pdf, settings.configuration);
        }

        let instance_id = stable_hash_base64(pdf.as_bytes());
        let document_id = match &metadata {
            Some(metadata) => match (&metadata.document_id, &metadata.title, &metadata.authors) {
                (Some(document_id), _, _) => stable_hash_base64(&(version.as_str(), document_id)),
                (None, Some(_), Some(_)) => {
                    stable_hash_base64(&(version.as_str(), &metadata.title, &metadata.authors))
                }
                _ => instance_id.clone(),
            },
            None => instance_id.clone(),
        };

        let mut xmp = XmpWriter::new(settings.pretty);
        if let Some(metadata) = &metadata {
            metadata
                .serialize_xmp_metadata(&mut xmp, self, &instance_id)
                .map_err(Error::Xmp)?;
        }
        pdf.set_file_id((
            document_id.as_bytes().to_vec(),
            instance_id.as_bytes().to_vec(),
        ));

        let named_destinations = std::mem::take(&mut self.named_destinations);
        let embedded_files = std::mem::take(&mut self.embedded_files);
        let struct_tree_root = self.struct_tree_root;

        let metadata_ref = settings.xmp_metadata.then(|| next.bump());
        let catalog_ref = next.bump();
        let validators = settings.validators();
        let mut catalog = pdf.catalog(catalog_ref);
        catalog.pages(map(self.page_tree_ref));
        if let Some(reference) = metadata_ref {
            catalog.metadata(reference);
        }
        if let Some(forms) = parts.forms {
            catalog.pair(Name(b"AcroForm"), map(forms));
        }
        if let Some(labels) = parts.page_labels {
            catalog.pair(Name(b"PageLabels"), map(labels));
        }
        if let Some(intents) = parts.output_intents {
            catalog.pair(Name(b"OutputIntents"), map(intents));
        }
        match metadata
            .as_ref()
            .and_then(|metadata| metadata.language.as_ref())
        {
            Some(lang) => {
                catalog.lang(TextStr(lang));
            }
            None => self.register_validation_error(ValidationError::NoDocumentLanguage),
        }
        if let Some(root) = struct_tree_root {
            catalog.pair(Name(b"StructTreeRoot"), map(root));
            let mut mark_info = catalog.mark_info();
            mark_info.marked(true);
            if version >= PdfVersion::Pdf16 && version < PdfVersion::Pdf20 {
                // Required by PDF/UA.
                mark_info.suspects(false);
            }
            mark_info.finish();
        }

        let display_doc_title = validators.requires_display_doc_title()
            || metadata
                .as_ref()
                .is_some_and(|metadata| metadata.display_doc_title);
        let text_direction = metadata
            .as_ref()
            .and_then(|metadata| metadata.text_direction);
        if display_doc_title || text_direction.is_some() {
            let mut preferences = catalog.viewer_preferences();
            if display_doc_title {
                preferences.display_doc_title(true);
            }
            if let Some(direction) = text_direction {
                preferences.direction(direction.to_pdf());
            }
        }
        if let Some(layout) = metadata.as_ref().and_then(|metadata| metadata.page_layout) {
            // The two-page layouts are new in PDF 1.5.
            if version >= PdfVersion::Pdf15
                || !matches!(
                    layout,
                    crate::pdf::metadata::PageLayout::TwoPageLeft
                        | crate::pdf::metadata::PageLayout::TwoPageRight
                )
            {
                catalog.page_layout(layout.to_pdf());
            }
        }
        if let Some(outline) = parts.outline {
            catalog.outlines(map(outline));
        }

        let write_embedded_files =
            !embedded_files.is_empty() || validators.requires_embedded_files_when_empty();
        if !named_destinations.is_empty() || write_embedded_files {
            let mut names = catalog.names();
            if !named_destinations.is_empty() {
                let mut tree = names.destinations();
                let mut entries = tree.names();
                let mut sorted: Vec<_> = named_destinations.into_iter().collect();
                sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
                for (name, (reference, _)) in sorted {
                    entries.insert(Str(name.as_bytes()), map(reference));
                }
                entries.finish();
                tree.finish();
            }
            if write_embedded_files {
                let mut tree = names.embedded_files();
                let mut entries = tree.names();
                for (name, reference) in &embedded_files {
                    entries.insert(Str(name.as_bytes()), map(*reference));
                }
            }
        }
        if !embedded_files.is_empty() && settings.supports_associated_files() {
            let mut files = catalog.insert(Name(b"AF")).array();
            for reference in embedded_files.values() {
                files.item(map(*reference)).finish();
            }
        }
        catalog.finish();

        // The validation errors are final now.
        let conforming = self.seal_validation(pdf.limits().clone(), next);
        if let Some(reference) = metadata_ref {
            let extension_schemas = metadata
                .as_ref()
                .map(|metadata| metadata.extension_schemas(conforming))
                .unwrap_or_default();
            conforming.write_xmp(&mut xmp, extension_schemas);
            xmp.element("NPages", Namespace::XMP_PAGED)
                .value(self.page_infos.len());
            xmp.element("format", Namespace::DUBLIN_CORE)
                .value("application/pdf");
            xmp.element("InstanceID", Namespace::XMP_MEDIA)
                .value(&instance_id);
            xmp.element("DocumentID", Namespace::XMP_MEDIA)
                .value(&document_id);
            xmp.element("RenditionClass", Namespace::XMP_MEDIA)
                .value("proof");
            xmp.element("PDFVersion", Namespace::ADOBE_PDF)
                .value(version.number());

            let packet = xmp.finish();
            let mut stream = pdf.stream(reference, packet.as_bytes());
            stream
                .pair(Name(b"Type"), Name(b"Metadata"))
                .pair(Name(b"Subtype"), Name(b"XML"));
            if let Some(schema) = parts.xmp_schema {
                stream.insert(Name(b"AF")).array().item(map(schema));
            }
            stream.finish();
        }
        Ok(pdf.finish())
    }

    /// Checks the implementation limits and returns the conforming validators.
    fn seal_validation(&mut self, limits: Limits, next_ref: Ref) -> Validators {
        self.register_limits(&limits);
        self.check_validator_limits(next_ref);
        self.conforming_validators()
    }
}

impl Serializer {
    /// Numbers the parent-tree entry of a form XObject that holds marked content. Returns
    /// `None` if tagging is disabled.
    pub(crate) fn register_xobject_struct_parent(
        &mut self,
        tag: u32,
        mcids: u32,
        object: Ref,
    ) -> Option<i32> {
        self.xobject_tag_refs.insert(tag, object);
        self.register_struct_parent(StructParent::XObject { tag, mcids })
    }

    /// Numbers a parent-tree entry; the number is written as `/StructParents` or
    /// `/StructParent`. Returns `None` if tagging is disabled.
    pub(crate) fn register_struct_parent(&mut self, parent: StructParent) -> Option<i32> {
        if !self.settings.enable_tagging {
            return None;
        }
        let number = i32::try_from(self.struct_parents.len()).ok()?;
        self.struct_parents.push(parent);
        Some(number)
    }
}
