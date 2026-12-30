//! The notes of boxes and texts. They are not boxes, so they cannot change
//! the layout.

use std::ops::Range;
use std::sync::Arc;

use super::{BoxId, Builder};
use crate::error::{Error, ErrorCode};
use crate::hash::FxHashMap;
use crate::ir::NoteNode;
use crate::notes::NoteText;

/// All notes of a document.
#[derive(Default)]
pub(in crate::layout) struct Notes {
    list: Vec<Arc<NoteText>>,
    /// The notes in the corners of boxes; those in texts are in their inline
    /// content.
    boxes: FxHashMap<BoxId, Range<u32>>,
    /// The notes in the corners of pages, by the box of the page's content.
    pages: FxHashMap<BoxId, Range<u32>>,
}

impl Notes {
    pub(in crate::layout) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The indices of the notes in the corner of box `id`.
    pub(in crate::layout) fn of(&self, id: BoxId) -> Range<u32> {
        self.boxes.get(&id).cloned().unwrap_or_default()
    }

    /// The indices of the notes in the corner of the page with the box `root`.
    pub(in crate::layout) fn of_page(&self, root: BoxId) -> Range<u32> {
        self.pages.get(&root).cloned().unwrap_or_default()
    }

    pub(in crate::layout) fn get(&self, index: u32) -> Option<&Arc<NoteText>> {
        self.list.get(index as usize)
    }

    /// Adds `note` and returns its index.
    pub(super) fn add(&mut self, note: &NoteNode) -> Result<u32, Error> {
        let index = self.next()?;
        self.list.push(Arc::new(NoteText::new(note)));
        Ok(index)
    }

    fn add_all(&mut self, notes: &[NoteNode]) -> Result<Range<u32>, Error> {
        let start = self.next()?;
        for note in notes {
            self.add(note)?;
        }
        Ok(start..self.next()?)
    }

    fn next(&self) -> Result<u32, Error> {
        u32::try_from(self.list.len())
            .map_err(|_| Error::new(ErrorCode::LimitExceeded, "too many notes"))
    }
}

impl Builder<'_> {
    /// Puts `notes` into the corner of box `id`.
    #[inline]
    pub(super) fn box_notes(&mut self, id: BoxId, notes: &[NoteNode]) -> Result<(), Error> {
        if !notes.is_empty() {
            let indices = self.tree.notes.add_all(notes)?;
            self.tree.notes.boxes.insert(id, indices);
        }
        Ok(())
    }

    /// Puts `notes` into the corner of the page with the box `root`.
    pub(super) fn page_notes(&mut self, root: BoxId, notes: &[NoteNode]) -> Result<(), Error> {
        if !notes.is_empty() {
            let indices = self.tree.notes.add_all(notes)?;
            self.tree.notes.pages.insert(root, indices);
        }
        Ok(())
    }
}
