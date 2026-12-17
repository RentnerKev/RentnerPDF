//! Bookmarks. Those that lead to an exported page stay in their order, below
//! the same parents; a parent of another page keeps its title as a heading.

use crate::hash::FxHashSet;
use crate::pdf::syntax::object::{Dict, MaybeRef, ObjRef, Object};
use crate::pdf::writer::{Chunk, Name, Ref};

use super::copy::{Copier, Result, Shared};
use super::destinations::Destination;

/// Deeper bookmarks are left out, which bounds the recursion.
const MAX_OUTLINE_DEPTH: usize = 64;

struct Bookmark {
    source: Dict,
    destination: Option<Destination>,
    /// Whether its children show while the document is opened.
    open: bool,
    children: Vec<Self>,
}

/// How many bookmarks a list shows while the document is opened.
fn visible(bookmarks: &[Bookmark]) -> usize {
    bookmarks
        .iter()
        .map(|bookmark| match bookmark.open {
            true => 1 + visible(&bookmark.children),
            false => 1,
        })
        .sum()
}

impl Copier<'_> {
    /// The bookmarks that lead to an exported page.
    fn read_outline(&mut self, catalog: &Dict) -> Result<Vec<Bookmark>> {
        let Some(root) = self.dict_entry(catalog, b"Outlines")? else {
            return Ok(Vec::new());
        };
        let mut visited = FxHashSet::default();
        self.read_bookmarks(root.get_ref(b"First"), 0, &mut visited)
    }

    /// Reads a bookmark and those after it, without the ones that lead to no
    /// exported page.
    fn read_bookmarks(
        &mut self,
        mut next: Option<ObjRef>,
        depth: usize,
        visited: &mut FxHashSet<ObjRef>,
    ) -> Result<Vec<Bookmark>> {
        let mut bookmarks = Vec::new();
        if depth >= MAX_OUTLINE_DEPTH {
            return Ok(bookmarks);
        }
        while let Some(id) = next
            && visited.insert(id)
            && let Some(source) = self.object(id)?.and_then(Object::into_dict)
        {
            self.shared.charge_bytes(source.data().len())?;
            next = source.get_ref(b"Next");
            let target = match self.dict_entry(&source, b"A")? {
                Some(action) if self.is_named(&action, b"S", b"GoTo")? => {
                    self.entry(&action, b"D")?
                }
                Some(_) => None,
                None => self.entry(&source, b"Dest")?,
            };
            let destination = self.destination(target)?;
            let children = self.read_bookmarks(source.get_ref(b"First"), depth + 1, visited)?;
            if destination.is_some() || !children.is_empty() {
                let count = self.entry(&source, b"Count")?;
                let open = matches!(count, Some(Object::Number(count)) if count > 0.0);
                bookmarks.push(Bookmark {
                    source,
                    destination,
                    open,
                    children,
                });
            }
        }
        Ok(bookmarks)
    }

    /// Writes bookmarks as a part of the list `targets` below `parent`, from
    /// the place `start` on.
    fn write_bookmarks(
        &mut self,
        bookmarks: &[Bookmark],
        parent: Ref,
        targets: &[Ref],
        start: usize,
        chunk: &mut Chunk,
    ) -> Result<()> {
        for (index, bookmark) in (start..).zip(bookmarks) {
            let target = targets[index];
            let children = &bookmark.children;
            let kids: Vec<Ref> = children.iter().map(|_| self.allocate()).collect();
            self.write_bookmarks(children, target, &kids, 0, chunk)?;
            let mut output = chunk.indirect(target).dict();
            if let Some(title) = self.entry(&bookmark.source, b"Title")? {
                self.write_value(MaybeRef::NotRef(title), output.insert(Name(b"Title")))?;
            }
            output.pair(Name(b"Parent"), parent);
            if let Some(&previous) = index.checked_sub(1).and_then(|index| targets.get(index)) {
                output.pair(Name(b"Prev"), previous);
            }
            if let Some(&next) = targets.get(index + 1) {
                output.pair(Name(b"Next"), next);
            }
            if let [first, ..] = kids[..]
                && let [.., last] = kids[..]
            {
                // A negative count is that of a closed bookmark.
                let count = visible(children).try_into().unwrap_or(i64::MAX);
                output
                    .pair(Name(b"First"), first)
                    .pair(Name(b"Last"), last)
                    .pair(Name(b"Count"), if bookmark.open { count } else { -count });
            }
            if let Some(destination) = &bookmark.destination {
                self.write_destination(destination, output.insert(Name(b"Dest")))?;
            }
            self.write_keys(&bookmark.source, &[b"C", b"F"], &mut output)?;
        }
        Ok(())
    }
}

/// Writes the bookmarks of all documents in one list, one document after the
/// other.
pub(super) fn write_outline(
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    shared: &Shared<'_>,
    chunk: &mut Chunk,
    current: &mut usize,
) -> Result<Option<Ref>> {
    let mut lists = Vec::with_capacity(copiers.len());
    for (position, (copier, catalog)) in copiers.iter_mut().zip(catalogs).enumerate() {
        *current = position;
        lists.push(copier.read_outline(catalog)?);
    }
    let targets: Vec<Ref> = lists.iter().flatten().map(|_| shared.allocate()).collect();
    let (Some(&first), Some(&last)) = (targets.first(), targets.last()) else {
        return Ok(None);
    };
    let outline = shared.allocate();
    let mut start = 0;
    for (position, (copier, bookmarks)) in copiers.iter_mut().zip(&lists).enumerate() {
        *current = position;
        copier.write_bookmarks(bookmarks, outline, &targets, start, chunk)?;
        start += bookmarks.len();
    }
    let count: usize = lists.iter().map(|bookmarks| visible(bookmarks)).sum();
    chunk
        .indirect(outline)
        .dict()
        .pair(Name(b"Type"), Name(b"Outlines"))
        .pair(Name(b"First"), first)
        .pair(Name(b"Last"), last)
        .pair(Name(b"Count"), count);
    Ok(Some(outline))
}
