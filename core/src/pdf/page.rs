//! Pages.
//!
//! A [`Page`] is created by `Document::start_page_with` and drawn on through
//! [`Page::surface`]. The surface has the origin in the top-left corner and the y axis
//! pointing down; the page's content stream starts with a transform that flips it to the PDF
//! coordinate system. The finished page is queued in the serializer; its objects are written
//! when the document is finished.
//!

use std::num::NonZeroU32;

use crate::geometry::matrix::{Bounds, Matrix};
use crate::geometry::{Rect, Size};
use crate::pdf::annotation::{Annotation, AnnotationType};
use crate::pdf::configure::{ValidationError, VersionedFeature};
use crate::pdf::content::ContentBuilder;
use crate::pdf::error::Result;
use crate::pdf::form::FormField;
use crate::pdf::resource::ResourceDictionary;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::surface::Surface;
use crate::pdf::tagging::{Identifier, IdentifierType, StructParent};
use crate::pdf::writer::types::{NumberingStyle as PdfNumberingStyle, TabOrder};
use crate::pdf::writer::writers::{NumberTree, PageLabel as PdfPageLabel};
use crate::pdf::writer::{Chunk, Finish, Ref, TextStr};

/// Settings of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSettings {
    media_box: Rect,
    page_label: PageLabel,
    crop_box: Option<Rect>,
    bleed_box: Option<Rect>,
    trim_box: Option<Rect>,
    art_box: Option<Rect>,
}

impl Default for PageSettings {
    /// An A4 page.
    fn default() -> Self {
        Self::new(Rect::new(0.0, 0.0, 595.0, 842.0))
    }
}

impl PageSettings {
    /// Settings for a page with the given media box in surface coordinates.
    pub fn new(media_box: Rect) -> Self {
        Self {
            media_box,
            page_label: PageLabel::default(),
            crop_box: None,
            bleed_box: None,
            trim_box: None,
            art_box: None,
        }
    }

    /// Settings for a page of the given size with the media box at the origin; `None` unless
    /// both sides are finite and greater than zero.
    pub fn from_wh(width: f64, height: f64) -> Option<Self> {
        let valid = width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0;
        valid.then(|| Self::new(Rect::new(0.0, 0.0, width, height)))
    }

    /// Sets the page label.
    pub fn with_page_label(mut self, page_label: PageLabel) -> Self {
        self.page_label = page_label;
        self
    }

    /// Sets the crop box, the region the page is clipped to when displayed.
    pub fn with_crop_box(mut self, crop_box: Option<Rect>) -> Self {
        self.crop_box = crop_box;
        self
    }

    /// Sets the bleed box.
    pub fn with_bleed_box(mut self, bleed_box: Option<Rect>) -> Self {
        self.bleed_box = bleed_box;
        self
    }

    /// Sets the trim box.
    pub fn with_trim_box(mut self, trim_box: Option<Rect>) -> Self {
        self.trim_box = trim_box;
        self
    }

    /// Sets the art box.
    pub fn with_art_box(mut self, art_box: Option<Rect>) -> Self {
        self.art_box = art_box;
        self
    }

    /// The media box.
    pub fn media_box(&self) -> Rect {
        self.media_box
    }

    /// The size of the media box.
    pub fn size(&self) -> Size {
        self.media_box.size()
    }

    /// The height that converts surface coordinates to PDF coordinates.
    fn surface_height(&self) -> f32 {
        self.media_box.height() as f32
    }
}

/// The transform from surface coordinates to PDF page coordinates.
pub(crate) fn page_root_transform(height: f32) -> Matrix {
    Matrix::from_row(1.0, 0.0, 0.0, -1.0, 0.0, height)
}

/// A page being drawn.
pub struct Page<'a> {
    ser: &'a mut Serializer,
    settings: PageSettings,
    index: usize,
    stream: Stream,
    mcids: u32,
    annotations: Vec<Annotation>,
}

impl<'a> Page<'a> {
    pub(crate) fn new(ser: &'a mut Serializer, index: usize, settings: PageSettings) -> Self {
        Self {
            ser,
            settings,
            index,
            stream: Stream::empty(),
            mcids: 0,
            annotations: Vec::new(),
        }
    }

    /// The index of the page in the document.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Adds an annotation to the page.
    pub fn add_annotation(&mut self, annotation: Annotation) {
        self.annotations.push(annotation);
    }

    /// Adds an annotation and returns the identifier to place in the
    /// [`TagTree`](crate::pdf::tagging::TagTree), for example as the child of a link element. An
    /// annotation that is in the tag tree is read by assistive technology in its reading
    /// order. The identifier is inert if the document has no tagging.
    pub fn add_tagged_annotation(&mut self, mut annotation: Annotation) -> Identifier {
        let index = self.annotations.len();
        let parent = self.ser.register_struct_parent(StructParent::Annotation {
            page: self.index,
            index,
        });
        annotation.struct_parent = parent;
        self.add_annotation(annotation);
        match parent {
            None => Identifier::dummy(),
            Some(_) => Identifier::new(IdentifierType::Annotation {
                page_index: self.index,
                annotation_index: index,
            }),
        }
    }

    /// Adds the widget annotation of a form field, which connects the two, and returns its
    /// identifier for the tag tree. Push the field to the
    /// [`FieldTree`](crate::pdf::form::FieldTree) as well.
    pub fn add_widget_annotation<T>(
        &mut self,
        field: &mut FormField<T>,
        mut annotation: Annotation,
    ) -> Identifier {
        let parent = match field.identifier {
            Some(reference) => reference,
            None => {
                let reference = self.ser.new_ref();
                field.identifier = Some(reference);
                reference
            }
        };
        if matches!(annotation.annotation_type, AnnotationType::Widget(_)) {
            annotation.widget_parent = Some(parent);
        } else {
            self.ser
                .report_misuse("add_widget_annotation needs a widget annotation");
        }
        let index = self.annotations.len();
        field.annotations.push((self.index, index));
        let identifier = self.add_tagged_annotation(annotation);
        debug_assert!(self.annotations.len() == index + 1);
        identifier
    }

    /// The surface to draw on. Calling this again discards what was drawn before.
    pub fn surface(&mut self) -> Surface<'_> {
        let root = page_root_transform(self.settings.surface_height());
        let content = ContentBuilder::new(root, false, self.ser);
        let tagging = self.ser.settings.enable_tagging.then_some(self.index);
        let Self {
            ser, stream, mcids, ..
        } = self;
        let finish = Box::new(move |finished: Stream, count: u32| {
            *stream = finished;
            *mcids = count;
        });
        Surface::new(ser, content, Matrix::IDENTITY, tagging, finish)
    }

    /// Finishes the page; the same as dropping it.
    pub fn finish(self) {}
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        let stream = std::mem::replace(&mut self.stream, Stream::empty());
        let struct_parent = (self.mcids > 0)
            .then(|| {
                self.ser.register_struct_parent(StructParent::Page {
                    index: self.index,
                    mcids: self.mcids,
                })
            })
            .flatten();
        let page = InternalPage::new(
            stream,
            self.ser,
            std::mem::take(&mut self.annotations),
            struct_parent,
            std::mem::take(&mut self.settings),
            self.index,
        );
        self.ser.register_page(page);
    }
}

impl Default for PageLabel {
    fn default() -> Self {
        Self::new(None, None, None)
    }
}

/// The content stream of a page.
enum PageContent {
    /// Uncompressed, waiting for `compress_pending_pages` or the end of the document.
    Pending(Vec<u8>),
    /// The stream object.
    Ready(Chunk),
}

pub(crate) struct InternalPage {
    stream_ref: Ref,
    pub(crate) reference: Ref,
    resources: ResourceDictionary,
    content: PageContent,
    settings: PageSettings,
    index: usize,
    struct_parent: Option<i32>,
    annotations: Vec<Annotation>,
}

impl InternalPage {
    fn new(
        mut stream: Stream,
        ser: &mut Serializer,
        annotations: Vec<Annotation>,
        struct_parent: Option<i32>,
        settings: PageSettings,
        index: usize,
    ) -> Self {
        for error in std::mem::take(&mut stream.validation_errors) {
            ser.register_validation_error(error);
        }
        let stream_ref = ser.new_ref();
        let resources = std::mem::take(&mut stream.resources);
        let deferred = ser.defer_page_compression
            && ser.settings.compress_content_streams
            && !ser.settings.ascii_compatible;
        let content = if deferred {
            PageContent::Pending(stream.content)
        } else {
            let filtered = ser.filter_stream_content(&stream.content);
            let mut chunk = ser.new_chunk();
            let mut object = chunk.stream(stream_ref, filtered.data());
            filtered.write_filters(&mut object);
            object.finish();
            PageContent::Ready(chunk)
        };
        Self {
            stream_ref,
            reference: stream_ref,
            resources,
            content,
            settings,
            index,
            struct_parent,
            annotations,
        }
    }

    pub(crate) fn is_pending(&self) -> bool {
        matches!(self.content, PageContent::Pending(_))
    }

    pub(crate) fn pending_bytes(&self) -> Option<&[u8]> {
        match &self.content {
            PageContent::Pending(bytes) => Some(bytes),
            PageContent::Ready(_) => None,
        }
    }

    /// Stores the compressed content stream of a pending page.
    pub(crate) fn finish_with_deflated(&mut self, deflated: Vec<u8>, ser: &Serializer) {
        if !self.is_pending() {
            return;
        }
        let filtered = ser.filter_stream_deflated(&deflated);
        let mut chunk = ser.new_chunk();
        let mut object = chunk.stream(self.stream_ref, filtered.data());
        filtered.write_filters(&mut object);
        object.finish();
        self.content = PageContent::Ready(chunk);
    }

    /// Writes the page, its resources and its annotations.
    pub(crate) fn serialize(mut self, ser: &mut Serializer) -> Result<()> {
        // A page that was never compressed is compressed now.
        if let Some(bytes) = self.pending_bytes() {
            let deflated = crate::deflate::encode_zlib(bytes);
            self.finish_with_deflated(deflated, ser);
        }
        let height = self.settings.surface_height();
        let reference = self.reference_of_page(ser);
        let has_annotations = !self.annotations.is_empty();
        let mut annotation_refs = Vec::new();
        for annotation in std::mem::take(&mut self.annotations) {
            let reference = ser.new_ref();
            annotation.serialize(ser, reference, height)?;
            annotation_refs.push(AnnotationInfo {
                reference,
                parent: None,
            });
        }

        let mut chunk = ser.new_chunk();
        {
            let mut page = chunk.page(reference);
            self.resources.write_to(&mut page, ser);

            let root = page_root_transform(height);
            let flip = |rect: Rect| Bounds::from_rect(rect).map(|b| b.transform(root).pdf_rect());
            if let Some(media_box) = flip(self.settings.media_box) {
                page.media_box(media_box);
            }
            if let Some(rect) = self.settings.crop_box.and_then(flip) {
                page.crop_box(rect);
            }
            if let Some(rect) = self.settings.bleed_box.and_then(flip) {
                page.bleed_box(rect);
            }
            if let Some(rect) = self.settings.trim_box.and_then(flip) {
                page.trim_box(rect);
            }
            if let Some(rect) = self.settings.art_box.and_then(flip) {
                page.art_box(rect);
            }
            if let Some(parent) = self.struct_parent {
                page.struct_parents(parent);
            }

            // The reading order of annotations matters only if there are annotations, but PDF/UA
            // checkers want the key on every page of a tagged document.
            let validators = ser.settings.validators();
            let tabbing = VersionedFeature::StructureOrderTabbing.minimum_pdf_version();
            let version = ser.settings.pdf_version();
            if (has_annotations
                || ((validators.accessibility().is_some() || validators.requires_tagging())
                    && version >= tabbing))
                && ser.settings.enable_tagging
            {
                if version >= tabbing {
                    page.tab_order(TabOrder::StructureOrder);
                } else {
                    let location = ser.location;
                    ser.register_validation_error(ValidationError::RequiresNewerPdfVersion(
                        VersionedFeature::StructureOrderTabbing,
                        location,
                    ));
                }
            }
            page.parent(ser.page_tree_ref);
            page.contents(self.stream_ref);
            if !annotation_refs.is_empty() {
                page.annotations(
                    annotation_refs
                        .iter()
                        .map(|annotation| annotation.reference),
                );
            }
            page.finish();
        }
        ser.chunk(Section::Pages).extend(&chunk);
        if let Some(info) = ser.page_infos.get_mut(self.index) {
            info.annotations = annotation_refs;
        }
        if let PageContent::Ready(stream) = &self.content {
            ser.chunk(Section::PageStreams).extend(stream);
        }
        Ok(())
    }

    fn reference_of_page(&self, ser: &Serializer) -> Ref {
        ser.page_infos
            .get(self.index)
            .map_or(self.reference, |info| info.reference)
    }
}

impl Serializer {
    /// Queues a finished page. Its objects are written by `finish`.
    pub(crate) fn register_page(&mut self, page: InternalPage) {
        let reference = self.new_ref();
        self.page_infos.push(PageInfo {
            reference,
            surface_height: page.settings.surface_height(),
            annotations: Vec::new(),
            page_label: page.settings.page_label.clone(),
        });
        self.pages.push(page);
    }
}

/// What the serializer remembers of a page after it was queued.
pub(crate) struct PageInfo {
    pub(crate) reference: Ref,
    pub(crate) surface_height: f32,
    /// The annotation objects, filled when the page is written.
    pub(crate) annotations: Vec<AnnotationInfo>,
    pub(crate) page_label: PageLabel,
}

/// An annotation after it was written.
pub(crate) struct AnnotationInfo {
    pub(crate) reference: Ref,
    /// The structure element the annotation is the child of, once the tag tree is written.
    pub(crate) parent: Option<Ref>,
}

/// How a page is numbered.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum NumberingStyle {
    /// Decimal Arabic numerals.
    Arabic,
    /// Lowercase Roman numerals.
    LowerRoman,
    /// Uppercase Roman numerals.
    UpperRoman,
    /// Lowercase letters.
    LowerAlpha,
    /// Uppercase letters.
    UpperAlpha,
}

impl NumberingStyle {
    fn to_pdf(self) -> PdfNumberingStyle {
        match self {
            Self::Arabic => PdfNumberingStyle::Arabic,
            Self::LowerRoman => PdfNumberingStyle::LowerRoman,
            Self::UpperRoman => PdfNumberingStyle::UpperRoman,
            Self::LowerAlpha => PdfNumberingStyle::LowerAlpha,
            Self::UpperAlpha => PdfNumberingStyle::UpperAlpha,
        }
    }
}

/// The label of a page: a numbering style, a prefix and the number of the first page.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct PageLabel {
    style: Option<NumberingStyle>,
    prefix: Option<String>,
    offset: Option<NonZeroU32>,
}

impl PageLabel {
    /// A page label.
    pub fn new(
        style: Option<NumberingStyle>,
        prefix: Option<String>,
        offset: Option<NonZeroU32>,
    ) -> Self {
        Self {
            style,
            prefix,
            offset,
        }
    }

    fn is_empty(&self) -> bool {
        self.style.is_none() && self.prefix.is_none() && self.offset.is_none()
    }
}

impl Cacheable for PageLabel {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let mut label = ser
            .chunk(Section::PageLabels)
            .indirect(root)
            .start::<PdfPageLabel>();
        if let Some(style) = self.style {
            label.style(style.to_pdf());
        }
        if let Some(prefix) = &self.prefix {
            label.prefix(TextStr(prefix));
        }
        if let Some(offset) = self
            .offset
            .and_then(|offset| i32::try_from(offset.get()).ok())
        {
            label.offset(offset);
        }
        label.finish();
    }
}

/// The number tree of the labels of all pages.
pub(crate) struct PageLabelContainer<'a> {
    labels: &'a [PageLabel],
}

impl<'a> PageLabelContainer<'a> {
    /// `None` if no page has a label.
    pub(crate) fn new(labels: &'a [PageLabel]) -> Option<Self> {
        if labels.iter().all(PageLabel::is_empty) {
            None
        } else {
            Some(Self { labels })
        }
    }

    pub(crate) fn serialize(&self, ser: &mut Serializer, root: Ref) {
        // A page starts a new range unless it matches the label that started the current one.
        let mut entries: Vec<(usize, &PageLabel)> = Vec::new();
        let mut previous: Option<&PageLabel> = None;
        for (index, label) in self.labels.iter().enumerate() {
            let continues = previous.is_some_and(|previous| {
                previous.style == label.style
                    && previous.prefix == label.prefix
                    && previous.offset.map(NonZeroU32::get)
                        == label.offset.map(|offset| offset.get().wrapping_add(1))
            });
            if !continues {
                entries.push((index, label));
                previous = Some(label);
            }
        }
        let mut registered = Vec::with_capacity(entries.len());
        for (index, label) in entries {
            let reference = ser.register(label.clone());
            registered.push((i32::try_from(index).unwrap_or(i32::MAX), reference));
        }
        let mut chunk = ser.new_chunk();
        let mut tree = chunk.indirect(root).start::<NumberTree<Ref>>();
        let mut numbers = tree.nums();
        for (index, reference) in registered {
            numbers.insert(index, reference);
        }
        numbers.finish();
        tree.finish();
        ser.chunk(Section::PageLabelTree).extend(&chunk);
    }
}
