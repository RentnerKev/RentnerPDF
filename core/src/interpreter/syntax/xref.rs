//! Typed object access over the RentnerPDF document index.

use std::sync::Arc;

use crate::pdf::syntax::Pdf as ImportedPdf;
use crate::pdf::syntax::object::ObjRef;
use crate::pdf::syntax::{StreamEnd, StreamEnds};

use crate::interpreter::syntax::object::{Object, ObjectIdentifier, ObjectLike};
use crate::interpreter::syntax::reader::{Reader, ReaderContext, ReaderExt};

fn id(reference: ObjRef) -> ObjectIdentifier {
    ObjectIdentifier::new(reference.obj_number, reference.generation)
}

/// Typed access to the objects of an imported PDF.
#[derive(Clone, Default)]
pub struct XRef(Option<Arc<ImportedPdf>>);

impl core::fmt::Debug for XRef {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("XRef")
            .field("root", &self.root_id())
            .finish()
    }
}

impl XRef {
    pub(crate) fn new(pdf: Arc<ImportedPdf>) -> Self {
        Self(Some(pdf))
    }

    pub(crate) fn imported(&self) -> Option<&ImportedPdf> {
        self.0.as_deref()
    }
    pub(crate) fn dummy() -> &'static Self {
        &Self(None)
    }

    /// The catalog reference.
    pub fn root_id(&self) -> ObjectIdentifier {
        self.imported()
            .map_or(ObjectIdentifier::new(0, 0), |p| id(p.xref().root()))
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
        let (data, body) = pdf.xref().body(ObjRef {
            obj_number: reference.obj_number,
            generation: reference.gen_number,
        })?;
        let mut reader = Reader::new_with(data, body);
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

    /// Where the data ends that starts at `start` of `data` and should be `length` bytes long.
    pub(crate) fn stream_end(
        &self,
        data: &[u8],
        start: usize,
        length: Option<usize>,
    ) -> Option<StreamEnd> {
        match self.imported().and_then(|pdf| pdf.xref().file(data)) {
            Some(file) => file.stream_end(start, length),
            // A content stream or a value within an object, which its reader passes over once.
            None => StreamEnds::default().find(data, start, length),
        }
    }
}
