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

mod document;
mod settings;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::num::NonZeroU16;
use std::rc::Rc;
use std::sync::Arc;

pub use settings::{RenderSvgGlyphFn, SerializeSettings};

use crate::buffers::Buffers;
use crate::hash::SipHashable;
use crate::pdf::configure::{PdfVersion, ValidationError, ValidationReport, Validators};
use crate::pdf::destination::XyzDestination;
use crate::pdf::embedded_pdf::EmbeddedPdfs;
use crate::pdf::error::{Error, LimitError};
use crate::pdf::form::FieldTree;
use crate::pdf::metadata::Metadata;
use crate::pdf::outline::Outline;
use crate::pdf::page::{InternalPage, PageInfo};
use crate::pdf::surface::Location;
use crate::pdf::tagging::{StructParent, TagTree};
use crate::pdf::text::{Font, FontContainer, FontIdentifier, StandardFont};
use crate::pdf::view::OpeningView;
use crate::pdf::writer::{Chunk, Limits, Ref, Settings};

const STR_LEN: usize = 32767;
const NAME_LEN: usize = 127;
const DICT_LEN: usize = 4095;
const ARRAY_LEN: usize = 8191;
const MAX_FLOAT: f32 = 32767.0;
const MAX_OBJECTS: i32 = 8_388_607;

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

/// The state while a document is built and written.
pub(crate) struct Serializer {
    pub(crate) settings: Arc<SerializeSettings>,
    pub(crate) chunk_settings: Settings,
    next_ref: Ref,
    pub(crate) page_tree_ref: Ref,
    cache: HashMap<u128, Ref>,
    chunks: Vec<Chunk>,
    /// Where the buffer of the file comes from.
    pub(crate) buffers: Arc<Buffers>,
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
    /// The index of the container of each font in `fonts`.
    font_index: HashMap<Font, usize>,
    /// The references of the font objects, allocated when a content stream first uses them.
    font_refs: HashMap<FontIdentifier, Ref>,
    /// The standard fonts that form fields use.
    standard_font_refs: HashMap<StandardFont, Ref>,
    pub(crate) metadata: Option<Metadata>,
    pub(crate) outline: Option<Outline>,
    pub(crate) opening_view: Option<OpeningView>,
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
            buffers: Arc::default(),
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
            font_index: HashMap::new(),
            font_refs: HashMap::new(),
            standard_font_refs: HashMap::new(),
            metadata: None,
            outline: None,
            opening_view: None,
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
        if let Some(&index) = self.font_index.get(font) {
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
        compress_batch: impl FnOnce(Vec<Arc<Vec<u8>>>) -> Vec<Vec<u8>>,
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
        let contents = pending
            .iter()
            .filter_map(|&index| self.pages[index].pending_bytes().cloned())
            .collect();
        let compressed = compress_batch(contents);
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
