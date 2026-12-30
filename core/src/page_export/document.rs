//! Writes the new file: its pages in their order, then what the catalog says
//! about them. With several source documents, every page is copied from its
//! own one, and the parts of the catalog are joined.

use crate::hash::{FxHashSet, stable_hash_base64};
use crate::pdf::syntax::object::{Dict, Object};
use crate::pdf::syntax::{Page, Rect};
use crate::pdf::writer::{Dict as WriteDict, Name, Pdf as Output, Ref, Settings, Str};

use super::copy::{Copier, Result, Shared};
use super::form_share::read_forms;
use super::forms::write_forms;
use super::layers::write_layers;
use super::outline::write_outline;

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

/// A page of the new file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placed {
    /// The position of its source document.
    pub(super) document: usize,
    pub(super) page: usize,
    pub(super) rotation: i32,
}

struct NewPage<'a> {
    document: usize,
    source: &'a Page,
    target: Ref,
    rotation: i32,
    annotations: Vec<Ref>,
}

/// Writes `placed` pages. If this fails, `current` is the document it was
/// working on.
pub(super) fn write(
    copiers: &mut [Copier<'_>],
    placed: &[Placed],
    shared: &Shared<'_>,
    current: &mut usize,
) -> Result<Vec<u8>> {
    let settings = Settings { pretty: false };
    let mut output = Output::with_settings_and_capacity(settings, 0);
    let versions = copiers.iter().map(|copier| copier.pdf.version());
    let version = versions.max().unwrap_or(17);
    output.set_version(version / 10, version % 10);

    let tree = shared.allocate();
    let mut pages = Vec::with_capacity(placed.len());
    let mut own_pages = vec![Vec::new(); copiers.len()];
    for &Placed {
        document,
        page,
        rotation,
    } in placed
    {
        let copier = &mut copiers[document];
        let Some(source) = copier.pdf.pages().get(page) else {
            continue;
        };
        own_pages[document].push(pages.len());
        pages.push(NewPage {
            document,
            source,
            target: copier.place(source),
            rotation,
            annotations: Vec::new(),
        });
    }
    let mut catalogs = Vec::with_capacity(copiers.len());
    for (document, (copier, own)) in copiers.iter_mut().zip(&own_pages).enumerate() {
        *current = document;
        let targets = own
            .iter()
            .map(|&page| (pages[page].source, pages[page].target));
        let annotations = copier.select_annotations(targets)?;
        for (&page, annotations) in own.iter().zip(annotations) {
            pages[page].annotations = annotations;
        }
        catalogs.push(copier.catalog()?);
    }
    let forms = read_forms(copiers, &catalogs, current)?;

    output
        .indirect(tree)
        .dict()
        .pair(Name(b"Type"), Name(b"Pages"))
        .pair(Name(b"Count"), pages.len())
        .insert(Name(b"Kids"))
        .array()
        .items(pages.iter().map(|page| page.target));
    for page in pages {
        *current = page.document;
        let copier = &mut copiers[page.document];
        let mut entries = output.indirect(page.target).dict();
        entries
            .pair(Name(b"Type"), Name(b"Page"))
            .pair(Name(b"Parent"), tree);
        write_page(copier, page, &mut entries)?;
        drop(entries);
        // Write what a page needs next to it and release the parsed objects.
        copier.finish_pending(&mut output)?;
    }

    let outline = write_outline(copiers, &catalogs, shared, &mut output, current)?;
    let form = write_forms(copiers, &forms, shared, &mut output, current)?;
    write_info(copiers, &mut output, current)?;
    finish_pending(copiers, &mut output, current)?;

    let target = shared.allocate();
    let mut entries = output.catalog(target);
    entries.pages(tree);
    if let Some(outline) = outline {
        entries.outlines(outline);
    }
    if let Some(form) = form {
        entries.pair(Name(b"AcroForm"), form);
    }
    write_catalog(copiers, &catalogs, outline.is_some(), &mut entries, current)?;
    drop(entries);
    finish_pending(copiers, &mut output, current)?;

    let id = stable_hash_base64(output.as_bytes()).into_bytes();
    output.set_file_id((id.clone(), id));
    Ok(output.finish())
}

fn finish_pending(
    copiers: &mut [Copier<'_>],
    output: &mut Output,
    current: &mut usize,
) -> Result<()> {
    for (document, copier) in copiers.iter_mut().enumerate() {
        *current = document;
        copier.finish_pending(output)?;
    }
    Ok(())
}

/// Copies title, author and other details from the first document.
fn write_info(copiers: &mut [Copier<'_>], output: &mut Output, current: &mut usize) -> Result<()> {
    *current = 0;
    if let Some(copier) = copiers.first_mut()
        && let Some(id) = copier.pdf.xref().info()
        && let Some(info) = copier.object(id)?.and_then(Object::into_dict)
    {
        let mut output = output.document_info(copier.allocate());
        // The new file makes no claim to conform to a standard.
        copier.write_entries(&info, &mut output, |key| !key.starts_with(b"GTS_PDFX"))?;
    }
    Ok(())
}

fn write_page(copier: &mut Copier<'_>, page: NewPage<'_>, output: &mut WriteDict) -> Result<()> {
    let NewPage {
        source,
        rotation,
        annotations,
        ..
    } = page;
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
    if let Some(order) = copier.name_entry(source.raw(), b"Tabs")?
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
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    has_outline: bool,
    output: &mut WriteDict,
    current: &mut usize,
) -> Result<()> {
    if let Some((copier, catalog)) = copiers.first_mut().zip(catalogs.first()) {
        *current = 0;
        write_opening(copier, catalog, has_outline, output)?;
    }
    if let ([copier], [catalog]) = (&mut *copiers, catalogs) {
        let keys: &[&[u8]] = &[b"Lang", b"OutputIntents", b"URI"];
        copier.write_keys(catalog, keys, output)?;
    } else {
        write_joined(copiers, catalogs, output, current)?;
    }
    write_extensions(copiers, catalogs, output, current)?;
    write_layers(copiers, catalogs, output, current)
}

/// How a viewer opens the file. The first document decides.
fn write_opening(
    copier: &mut Copier<'_>,
    source: &Dict,
    has_outline: bool,
    output: &mut WriteDict,
) -> Result<()> {
    copier.write_keys(source, &[b"PageLayout"], output)?;
    if let Some(mode) = copier.name_entry(source, b"PageMode")?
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
    Ok(())
}

/// What several documents can say about one file. The language and the base of
/// web links hold for every page, so they stay only if all documents have the
/// same. An output intent describes the colors of its own pages alone.
fn write_joined(
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    output: &mut WriteDict,
    current: &mut usize,
) -> Result<()> {
    let mut languages = FxHashSet::default();
    let mut bases = FxHashSet::default();
    for (document, (copier, catalog)) in copiers.iter_mut().zip(catalogs).enumerate() {
        *current = document;
        languages.insert(copier.string_entry(catalog, b"Lang")?);
        bases.insert(match copier.dict_entry(catalog, b"URI")? {
            Some(uri) => copier.string_entry(&uri, b"Base")?,
            None => None,
        });
    }
    if languages.len() == 1
        && let Some(Some(language)) = languages.into_iter().next()
    {
        output.pair(Name(b"Lang"), Str(&language));
    }
    if bases.len() == 1
        && let Some(Some(base)) = bases.into_iter().next()
    {
        let mut uri = output.insert(Name(b"URI")).dict();
        uri.pair(Name(b"Base"), Str(&base));
    }
    Ok(())
}

/// The extensions of PDF that any document uses, in the catalog itself: the
/// encryption adds its own there.
fn write_extensions(
    copiers: &mut [Copier<'_>],
    catalogs: &[Dict],
    output: &mut WriteDict,
    current: &mut usize,
) -> Result<()> {
    let mut extensions = Vec::new();
    for (document, (copier, catalog)) in copiers.iter_mut().zip(catalogs).enumerate() {
        *current = document;
        if let Some(dict) = copier.dict_entry(catalog, b"Extensions")? {
            extensions.push((document, dict));
        }
    }
    if !extensions.is_empty() {
        let mut output = output.insert(Name(b"Extensions")).dict();
        let mut written = FxHashSet::default();
        for (document, dict) in &extensions {
            *current = *document;
            for (key, value) in dict.entries() {
                if written.insert(key.to_vec()) {
                    copiers[*document].write_entry(key, value, &mut output)?;
                }
            }
        }
    }
    Ok(())
}
