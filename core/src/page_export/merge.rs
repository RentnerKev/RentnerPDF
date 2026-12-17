//! Merges several documents: which pages come from which file, and where a
//! file that is used more than once counts as one document.

use crate::cancel::CancelToken;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode};
use crate::hash::FxHashSet;
use crate::pdf::syntax::{ParseWork, Pdf};

use super::copy::{Copier, Shared};
use super::document::{self, Placed};
use super::selection::{PageSelection, expand};
use super::{check_size, open, unsupported};

/// What [`Engine::merge_pdfs`] merges: PDF files in the order of the new
/// document, each whole or with a selection of its pages.
///
/// A file can appear several times, for example as a separator. The same
/// bytes count as one document as long as no page repeats, so that links
/// between its parts go on working.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdfMerge {
    sources: Vec<Vec<u8>>,
    parts: Vec<Part>,
    cancel: CancelToken,
}

/// Pages of the source at `source`; `None` for all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    source: usize,
    pages: Option<Vec<PageSelection>>,
}

impl PdfMerge {
    /// Nothing to merge yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The parts as the bindings pass them. Each one has the index of its
    /// source, the length of its selection, which is 0 for all pages, and the
    /// first page, the last page and the rotation of every entry.
    #[cfg(any(test, rentnerpdf_napi, rentnerpdf_wasm))]
    pub(crate) fn from_numbers(sources: Vec<Vec<u8>>, mut numbers: &[u32]) -> Result<Self, Error> {
        let mut parts = Vec::new();
        while let [source, entries, rest @ ..] = numbers {
            let (entries, rest) = rest
                .split_at_checked((*entries as usize).saturating_mul(3))
                .ok_or_else(incomplete)?;
            let (entries, _) = entries.as_chunks();
            let pages = entries
                .iter()
                .map(|&[first, last, rotation]| PageSelection::from_parts(first, last, rotation));
            parts.push(Part {
                source: *source as usize,
                pages: (!entries.is_empty()).then(|| pages.collect()),
            });
            numbers = rest;
        }
        if !numbers.is_empty() {
            return Err(incomplete());
        }
        Ok(Self {
            sources,
            parts,
            cancel: CancelToken::new(),
        })
    }

    /// Appends all pages of the PDF file `source`.
    #[must_use]
    pub fn document(self, source: Vec<u8>) -> Self {
        self.part(source, None)
    }

    /// Appends `pages` of the PDF file `source`.
    #[must_use]
    pub fn pages(self, source: Vec<u8>, pages: Vec<PageSelection>) -> Self {
        self.part(source, Some(pages))
    }

    fn part(mut self, source: Vec<u8>, pages: Option<Vec<PageSelection>>) -> Self {
        self.parts.push(Part {
            source: self.sources.len(),
            pages,
        });
        self.sources.push(source);
        self
    }

    /// Cancels the merge when `token` is cancelled: it stops at the next
    /// object with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }
}

/// A source document as one part of the new file.
struct Document {
    source: usize,
    /// The first part that uses it, which errors name.
    part: usize,
    pages: FxHashSet<usize>,
}

impl Engine {
    /// Writes a new PDF with the pages of several others, one after the
    /// other.
    ///
    /// The same files and selections always produce the same bytes. The
    /// engine's fonts are not used.
    ///
    /// ```
    /// use rentnerpdf::{Engine, EngineOptions, PageSelection, PdfMerge, RenderInput};
    ///
    /// let engine = Engine::new(EngineOptions::default())?;
    /// let cover = engine.render(br#"{"v":1,"pages":[{}]}"#)?;
    /// let report = engine.render(br#"{"v":1,"pages":[{},{},{}]}"#)?;
    /// let merge = PdfMerge::new()
    ///     .document(cover)
    ///     .pages(report, vec![PageSelection::range(0, 1)]);
    /// assert!(engine.merge_pdfs(merge)?.starts_with(b"%PDF-"));
    /// # Ok::<(), rentnerpdf::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The codes of [`Engine::export_pages`]. The path names the file, such as
    /// `sources[1]`, or the entry of its selection. The limits apply to all
    /// files together.
    pub fn merge_pdfs(&self, merge: PdfMerge) -> Result<Vec<u8>, Error> {
        let PdfMerge {
            sources,
            parts,
            cancel,
        } = merge;
        let _active = self.begin();
        let limits = self.limits();
        cancel.check()?;
        if parts.is_empty() {
            let message = "pass at least one PDF to merge";
            return Err(Error::new(ErrorCode::InvalidPageSelection, message).at("sources"));
        }
        check_size(sources.iter().map(Vec::len).sum(), limits)?;

        let budget = limits.max_letterhead_parse_bytes;
        let shared = Shared::new(budget, &cancel);
        let first_equal = first_equal(&sources);
        let mut sources: Vec<Option<Vec<u8>>> = sources.into_iter().map(Some).collect();
        let mut opened: Vec<Option<(Pdf, ParseWork)>> = sources.iter().map(|_| None).collect();
        let mut documents: Vec<Document> = Vec::new();
        let mut placed: Vec<Placed> = Vec::new();
        for (position, part) in parts.iter().enumerate() {
            cancel.check()?;
            let path = format!("sources[{position}]");
            let Some(&source) = first_equal.get(part.source) else {
                return Err(unsupported("the file is missing").at(path));
            };
            if let Some(bytes) = sources[source].take() {
                let file = open(bytes, &shared);
                opened[source] = Some(file.map_err(|stop| stop.into_error(budget).at(&path))?);
            }
            let Some((pdf, parse)) = &opened[source] else {
                continue;
            };
            let count = pdf.pages().len();
            let Some(last) = count.checked_sub(1) else {
                return Err(unsupported("the PDF has no pages").at(path));
            };
            let all = [PageSelection::range(0, last)];
            let pages = part.pages.as_deref().unwrap_or(&all);
            let pages = expand(pages, count, limits.max_pages, placed.len())
                .map_err(|error| below(error, &path))?;

            let fits = |document: &Document| {
                let mut pages = pages.iter();
                document.source == source && pages.all(|page| !document.pages.contains(&page.page))
            };
            let document = match documents.iter().position(fits) {
                Some(document) => document,
                None => {
                    if documents.iter().any(|document| document.source == source) {
                        // Another copy of everything its pages need.
                        shared
                            .charge(parse.bytes)
                            .map_err(|stop| stop.into_error(budget).at(&path))?;
                    }
                    documents.push(Document {
                        source,
                        part: position,
                        pages: FxHashSet::default(),
                    });
                    documents.len() - 1
                }
            };
            documents[document]
                .pages
                .extend(pages.iter().map(|page| page.page));
            placed.extend(pages.iter().map(|page| page.of(document)));
        }

        let files = documents
            .iter()
            .filter_map(|document| opened[document.source].as_ref());
        let mut copiers: Vec<_> = files
            .map(|(pdf, parse)| Copier::new(pdf, parse, &shared))
            .collect();
        let mut current = 0;
        document::write(&mut copiers, &placed, &shared, &mut current).map_err(|stop| {
            let error = stop.into_error(budget);
            match (error.code(), documents.get(current)) {
                (ErrorCode::Aborted, _) | (_, None) => error,
                (_, Some(document)) => error.at(format!("sources[{}]", document.part)),
            }
        })
    }
}

/// For every source, the first one with the same bytes.
fn first_equal(sources: &[Vec<u8>]) -> Vec<usize> {
    let mut lengths = crate::hash::FxHashMap::<usize, Vec<usize>>::default();
    let mut first = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        let candidates = lengths.entry(source.len()).or_default();
        let equal = candidates
            .iter()
            .copied()
            .find(|&candidate| sources[candidate] == *source);
        if equal.is_none() {
            candidates.push(index);
        }
        first.push(equal.unwrap_or(index));
    }
    first
}

#[cfg(any(test, rentnerpdf_napi, rentnerpdf_wasm))]
fn incomplete() -> Error {
    let message = "the list of PDFs to merge is incomplete";
    Error::new(ErrorCode::InvalidPageSelection, message)
}

/// The error of a selection as one of the file at `path`.
fn below(error: Error, path: &str) -> Error {
    let path = match error.path() {
        Some(entry) => format!("{path}.{entry}"),
        None => return error,
    };
    error.at(path)
}

#[cfg(test)]
mod tests {
    use super::{PdfMerge, first_equal};
    use crate::page_export::PageSelection;

    #[test]
    fn bindings_pass_parts_as_numbers() {
        let sources = [b"one".to_vec(), b"two".to_vec()];
        let merge = |numbers: &[u32]| {
            let merge = PdfMerge::from_numbers(sources.to_vec(), numbers).ok()?;
            Some((merge.sources, merge.parts))
        };
        let [one, two] = sources.clone();
        let pages = vec![
            PageSelection::range(2, 4),
            PageSelection::page(0).rotated(90),
        ];
        let expected = PdfMerge::new().document(one).pages(two, pages);
        assert_eq!(
            merge(&[0, 0, 1, 2, 2, 4, 0, 0, 0, 90]),
            Some((expected.sources, expected.parts))
        );
        assert_eq!(merge(&[0, 0, 1]), None);
        assert_eq!(merge(&[0, 2, 1, 1, 0]), None);
        assert_eq!(merge(&[0, u32::MAX]), None);
    }

    #[test]
    fn equal_files_are_one_source() {
        let sources = [&b"one"[..], b"two", b"three", b"two", b"one"].map(<[u8]>::to_vec);
        assert_eq!(first_equal(&sources), [0, 1, 2, 1, 0]);
    }
}
