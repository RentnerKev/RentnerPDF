//! Typed object access over the RentnerPDF document index.

use std::sync::{Arc, OnceLock};

use crate::pdf::syntax::Pdf as ImportedPdf;
use crate::pdf::syntax::object::ObjRef;

use crate::interpreter::syntax::metadata::Metadata;
use crate::interpreter::syntax::object::{
    self, DateTime, Dict, Object, ObjectIdentifier, ObjectLike,
};
use crate::interpreter::syntax::reader::{Reader, ReaderContext, ReaderExt};

fn id(reference: ObjRef) -> ObjectIdentifier {
    ObjectIdentifier::new(reference.obj_number, reference.generation)
}

/// Typed access to the objects of an imported PDF.
#[derive(Clone, Default)]
pub struct XRef(Option<Arc<Document>>);

struct Document {
    pdf: Arc<ImportedPdf>,
    metadata: OnceLock<Metadata>,
}

impl core::fmt::Debug for XRef {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("XRef")
            .field("root", &self.root_id())
            .finish()
    }
}

impl XRef {
    pub(crate) fn new(pdf: Arc<ImportedPdf>) -> Self {
        Self(Some(Arc::new(Document {
            pdf,
            metadata: OnceLock::new(),
        })))
    }

    pub(crate) fn imported(&self) -> Option<&ImportedPdf> {
        Some(&self.0.as_ref()?.pdf)
    }
    pub(crate) fn dummy() -> &'static Self {
        &Self(None)
    }
    pub(crate) fn len(&self) -> usize {
        self.imported().map_or(0, |p| p.xref().len())
    }

    /// The catalog reference.
    pub fn root_id(&self) -> ObjectIdentifier {
        self.imported()
            .map_or(ObjectIdentifier::new(0, 0), |p| id(p.xref().root()))
    }

    /// Whether the catalog declares optional content.
    pub fn has_optional_content_groups(&self) -> bool {
        self.get::<Dict<'_>>(self.root_id())
            .and_then(|d| d.get::<Dict<'_>>(b"OCProperties"))
            .is_some()
    }

    pub(crate) fn metadata(&self) -> &Metadata {
        static EMPTY: OnceLock<Metadata> = OnceLock::new();
        let Some(document) = &self.0 else {
            return EMPTY.get_or_init(Metadata::default);
        };
        document.metadata.get_or_init(|| {
            let Some(dict) = document
                .pdf
                .xref()
                .info()
                .and_then(|mark| self.get::<Dict<'_>>(id(mark)))
            else {
                return Metadata::default();
            };
            let string = |key| {
                dict.get::<object::String<'_>>(key)
                    .map(|s| Box::from(s.as_bytes()))
            };
            let date = |key| {
                dict.get::<object::String<'_>>(key)
                    .and_then(|s| DateTime::from_bytes(&s))
            };
            Metadata {
                creation_date: date(b"CreationDate".as_slice()),
                modification_date: date(b"ModDate"),
                title: string(b"Title".as_slice()),
                author: string(b"Author"),
                subject: string(b"Subject"),
                keywords: string(b"Keywords"),
                creator: string(b"Creator"),
                producer: string(b"Producer"),
            }
        })
    }

    pub(crate) fn objects(&self) -> impl Iterator<Item = Object<'_>> {
        self.imported()
            .into_iter()
            .flat_map(|pdf| pdf.xref().ids_in_file_order())
            .filter_map(|reference| self.get(id(reference)))
    }

    /// Resolve an object using its number and generation.
    #[allow(private_bounds)]
    pub fn get<'a, T: ObjectLike<'a>>(&'a self, reference: ObjectIdentifier) -> Option<T> {
        self.get_with(reference, &ReaderContext::new(self, false))
    }

    pub(crate) fn get_with<'a, T: ObjectLike<'a>>(
        &'a self,
        reference: ObjectIdentifier,
        context: &ReaderContext<'a>,
    ) -> Option<T> {
        let pdf = self.imported()?;
        let body = pdf.xref().body(ObjRef {
            obj_number: reference.obj_number,
            generation: reference.gen_number,
        })?;
        let mut reader = Reader::new(body);
        reader.skip_white_spaces_and_comments();
        if context.parent_chain_contains(&reference) {
            return None;
        }
        let mut context = context.clone();
        context.parent_chain_push(reference);
        context.set_in_content_stream(false);
        context.set_obj_number(reference);
        reader.read_with_context(&context)
    }
}
