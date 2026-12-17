//! Exports pages of an existing PDF as a new document (#313): a selection in
//! any order, each page turned if asked for.
//!
//! The pages keep their encoded content, fonts and images, so text stays
//! selectable and vector graphics stay vectors. With the pages come their
//! annotations, the form fields on them, the bookmarks that lead to them and
//! the layers they use. Everything else of the source stays behind: see
//! `docs/usage.md`, "Export pages of a PDF".
//!
//! The source is untrusted. Reading and copying it counts against
//! [`Limits::max_letterhead_parse_bytes`](crate::Limits), like a letterhead.

mod annotations;
mod copy;
mod destinations;
mod forms;
mod layers;
mod outline;
mod resources;
mod selection;

pub use selection::PageSelection;

use crate::cancel::CancelToken;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode};
use crate::hash::stable_hash_base64;
use crate::limits::Limits;
use crate::pdf::syntax::object::{Dict, Object};
use crate::pdf::syntax::{self, LoadPdfError, MAX_PREDICTOR_ROW, Meter, Page, Pdf, Rect, Refusal};
use crate::pdf::writer::{Dict as WriteDict, Name, Pdf as Output, Ref, Settings};

use copy::{Copier, Stop};
use selection::Selected;

/// What [`Engine::export_pages`] exports: a PDF file and the pages to take
/// from it, in the order of the new document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageExport {
    source: Vec<u8>,
    pages: Vec<PageSelection>,
    cancel: CancelToken,
}

impl PageExport {
    /// Exports `pages` of the PDF file `source`.
    #[must_use]
    pub fn new(source: Vec<u8>, pages: Vec<PageSelection>) -> Self {
        Self {
            source,
            pages,
            cancel: CancelToken::new(),
        }
    }

    /// Cancels the export when `token` is cancelled: it stops at the next
    /// object with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }
}

impl Engine {
    /// Writes a new PDF with the selected pages of an existing one, in the
    /// order of the selection.
    ///
    /// The same file and selection always produce the same bytes. The engine's
    /// fonts are not used.
    ///
    /// ```
    /// use rentnerpdf::{Engine, EngineOptions, PageExport, PageSelection, RenderInput};
    ///
    /// let engine = Engine::new(EngineOptions::default())?;
    /// let source = engine.render(br#"{"v":1,"pages":[{},{},{}]}"#)?;
    /// let pages = vec![PageSelection::page(2).rotated(90), PageSelection::page(0)];
    /// let pdf = engine.export_pages(PageExport::new(source, pages))?;
    /// assert!(pdf.starts_with(b"%PDF-"));
    /// # Ok::<(), rentnerpdf::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorCode::InvalidPageSelection`] for an empty selection, a page the
    /// document does not have or a page selected twice,
    /// [`ErrorCode::UnsupportedPdf`] for a file that is damaged, encrypted or
    /// no PDF, [`ErrorCode::LimitExceeded`] beyond the engine's limits and
    /// [`ErrorCode::Aborted`] for a cancelled export.
    pub fn export_pages(&self, export: PageExport) -> Result<Vec<u8>, Error> {
        let PageExport {
            source,
            pages,
            cancel,
        } = export;
        let _active = self.begin();
        let limits = self.limits();
        cancel.check()?;
        check_size(source.len(), limits)?;
        // Files without the header can still be read, so this only picks the
        // message for those that cannot.
        let invalid = if source.starts_with(b"%PDF-") {
            "the PDF is damaged and cannot be read"
        } else {
            "the file is not a PDF"
        };
        let budget = limits.max_letterhead_parse_bytes;
        let refused = |refusal| refused(refusal, budget);
        let parse = syntax::parse_work(&source, budget).map_err(refused)?;
        let pdf = Pdf::new(source).map_err(|error| match error {
            LoadPdfError::Encrypted => refused(Refusal::Encrypted),
            LoadPdfError::Invalid => unsupported(invalid),
        })?;
        let pages = selection::expand(&pages, pdf.pages().len(), limits.max_pages)?;
        let meter = Meter::new(budget.saturating_sub(parse.bytes));
        let copier = Copier::new(&pdf, &parse, meter, &cancel);
        write(copier, &pages).map_err(|stop| match stop {
            Stop::Refused(refusal) => refused(refusal),
            Stop::Failed(error) => error,
        })
    }
}

/// Checks the size of a PDF before a binding copies it.
pub(crate) fn check_size(bytes: usize, limits: &Limits) -> Result<(), Error> {
    if bytes > limits.max_asset_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the PDF has {bytes} bytes, the limit is {} (maxAssetBytes)",
                limits.max_asset_bytes
            ),
        ));
    }
    Ok(())
}

/// Page entries that are copied as they are. `Thumb` shows the page before
/// its rotation, `B`, `DPart` and `SeparationInfo` describe the whole source,
/// and `AA` holds scripts of the document.
const PAGE_KEYS: &[&[u8]] = &[
    b"ArtBox",
    b"BleedBox",
    b"BoxColorInfo",
    b"Dur",
    b"Group",
    b"OutputIntents",
    b"Trans",
    b"TrimBox",
    b"UserUnit",
    b"VP",
];

fn write(mut copier: Copier<'_>, selected: &[Selected]) -> copy::Result<Vec<u8>> {
    let pdf = copier.pdf;
    let settings = Settings { pretty: false };
    let mut output = Output::with_settings_and_capacity(settings, 0);
    output.set_version(pdf.version() / 10, pdf.version() % 10);

    // Decide about every page before something refers to one.
    for page in pdf.pages() {
        if let Some(id) = page.raw().owner() {
            copier.decide(id, None);
        }
    }
    let tree = copier.allocate();
    let mut pages = Vec::with_capacity(selected.len());
    for selected in selected {
        let Some(source) = pdf.pages().get(selected.page) else {
            continue;
        };
        let target = copier.allocate();
        if let Some(id) = source.raw().owner() {
            copier.decide(id, Some(target));
            copier.pages.insert(id, target);
        }
        pages.push((source, target, selected.rotation));
    }
    let mut annotations = Vec::with_capacity(pages.len());
    for &(source, target, _) in &pages {
        annotations.push(copier.select_annotations(source, target)?);
    }

    output
        .indirect(tree)
        .dict()
        .pair(Name(b"Type"), Name(b"Pages"))
        .pair(Name(b"Count"), pages.len())
        .insert(Name(b"Kids"))
        .array()
        .items(pages.iter().map(|&(_, target, _)| target));
    for ((source, target, rotation), annotations) in pages.into_iter().zip(annotations) {
        let mut page = output.indirect(target).dict();
        page.pair(Name(b"Type"), Name(b"Page"))
            .pair(Name(b"Parent"), tree);
        write_page(&mut copier, source, rotation, annotations, &mut page)?;
        drop(page);
        // Write what a page needs next to it and release the parsed objects.
        copier.finish_pending(&mut output)?;
    }

    let root = pdf.xref().root();
    let catalog = copier.object(root)?.and_then(Object::into_dict);
    let catalog = catalog.unwrap_or_default();
    let outline = copier.write_outline(&catalog, &mut output)?;
    let form = copier.write_form(&catalog, &mut output)?;
    if let Some(id) = pdf.xref().info()
        && let Some(info) = copier.object(id)?.and_then(Object::into_dict)
    {
        let target = copier.allocate();
        let mut output = output.document_info(target);
        // The new file makes no claim to conform to a standard.
        copier.write_entries(&info, &mut output, |key| !key.starts_with(b"GTS_PDFX"))?;
    }
    copier.finish_pending(&mut output)?;

    let target = copier.allocate();
    let mut entries = output.catalog(target);
    entries.pages(tree);
    if let Some(outline) = outline {
        entries.outlines(outline);
    }
    if let Some(form) = form {
        entries.pair(Name(b"AcroForm"), form);
    }
    write_catalog(&mut copier, &catalog, outline.is_some(), &mut entries)?;
    drop(entries);
    copier.finish_pending(&mut output)?;

    let id = stable_hash_base64(output.as_bytes()).into_bytes();
    output.set_file_id((id.clone(), id));
    Ok(output.finish())
}

fn write_page(
    copier: &mut Copier<'_>,
    source: &Page,
    rotation: i32,
    annotations: Vec<Ref>,
    output: &mut WriteDict,
) -> copy::Result<()> {
    write_box(output, b"MediaBox", source.media_box());
    if source.crop_box() != source.media_box() {
        write_box(output, b"CropBox", source.crop_box());
    }
    let rotation = (source.rotation() + rotation).rem_euclid(360);
    if rotation != 0 {
        output.pair(Name(b"Rotate"), rotation);
    }
    let resources = copier.page_resources(source)?;
    copier.write_resources(&resources, &mut output.insert(Name(b"Resources")).dict())?;
    copier.write_contents(source, output)?;
    if !annotations.is_empty() {
        output.insert(Name(b"Annots")).array().items(annotations);
    }
    copier.write_keys(source.raw(), PAGE_KEYS, output)?;
    // The order of the tags is gone with them.
    if let Some(order) = source.raw().get::<Vec<u8>>(b"Tabs")
        && order != b"S"
    {
        output.pair(Name(b"Tabs"), Name(&order));
    }
    Ok(())
}

fn write_box(output: &mut WriteDict, key: &[u8], rect: Rect) {
    // The reader rounds to f32; its shortest digits are those of the source.
    let corners = [rect.x0, rect.y0, rect.x1, rect.y1].map(|value| value as f32);
    output.pair(Name(key), corners);
}

fn write_catalog(
    copier: &mut Copier<'_>,
    source: &Dict,
    has_outline: bool,
    output: &mut WriteDict,
) -> copy::Result<()> {
    copier.write_keys(
        source,
        &[
            b"Extensions",
            b"Lang",
            b"OutputIntents",
            b"PageLayout",
            b"URI",
        ],
        output,
    )?;
    if let Some(mode) = source.get::<Vec<u8>>(b"PageMode")
        && (has_outline || mode != b"UseOutlines")
        && mode != b"UseAttachments"
    {
        output.pair(Name(b"PageMode"), Name(&mode));
    }
    if let Some(preferences) = copier.dict_entry(source, b"ViewerPreferences")? {
        let mut output = output.insert(Name(b"ViewerPreferences")).dict();
        // The range counts the pages of the source.
        copier.write_entries(&preferences, &mut output, |key| key != b"PrintPageRange")?;
    }
    copier.write_layers(source, output)
}

fn unsupported(message: &str) -> Error {
    Error::new(ErrorCode::UnsupportedPdf, message)
}

fn refused(refusal: Refusal, budget: u64) -> Error {
    let message = match refusal {
        Refusal::Encrypted => {
            return unsupported(
                "the PDF is encrypted: pages of protected documents are not exported",
            );
        }
        Refusal::DirectStream => {
            return unsupported("the PDF contains a stream outside of an indirect object");
        }
        Refusal::Budget => format!(
            "reading and copying the PDF takes more work than the limit of {budget} bytes (maxLetterheadParseBytes)"
        ),
        Refusal::Predictor => format!(
            "a stream of the PDF has invalid predictor dimensions or rows beyond {MAX_PREDICTOR_ROW} bytes"
        ),
        Refusal::Structure(reason) => format!("the PDF exceeds a structural limit: {reason}"),
    };
    Error::new(ErrorCode::LimitExceeded, message)
}
