//! Writes a display list with krilla (D-20). krilla derives ToUnicode and
//! ActualText from each glyph's text range (and marks right-to-left words as
//! `/ReversedChars`), subsets the embedded fonts (a variable font instance
//! is a font of its own, instanced while subsetting), draws color glyphs as
//! Type 3 glyphs and embeds each image once, however often it is drawn; krilla-svg draws SVGs
//! as vectors, with their text as real text in the engine's fonts. Anchors
//! become named destinations, links become link annotations and the outline
//! becomes bookmarks. A document with a standard is validated by krilla
//! while it is written (see [`crate::standard`]); attachments become
//! embedded files. Tagged documents (`tags`) get marked content, tagged
//! link annotations and the structure tree.

mod tags;

use std::collections::HashMap;
use std::num::{NonZeroU32, NonZeroU64};
use std::ops::Range;
use std::sync::Arc;

use krilla::Document as PdfDocument;
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::{Destination, NamedDestination, XyzDestination};
use krilla::error::KrillaError;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::{NumberingStyle, PageLabel as PdfPageLabel, PageSettings};
use krilla::paint::{Fill as PdfFill, FillRule};
use krilla::surface::{Location, Surface};
use krilla::text::GlyphId;
use krilla_svg::{SurfaceExt, SvgSettings};

use crate::assets::Assets;
use crate::cancel::CancelToken;
use crate::display::{
    DisplayItem, DisplayList, Fill, FilledRect, ImageItem, LinkArea, LinkTarget, OutlineEntry,
    PageLabel, PdfPageItem, Position,
};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, PageNumberFormat};
use crate::text::{FontInstance, FontRegistry, ShapedGlyph};

struct PdfGlyph<'a>(&'a ShapedGlyph);

impl krilla::text::Glyph for PdfGlyph<'_> {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(self.0.id)
    }
    fn text_range(&self) -> Range<usize> {
        self.0.text.clone()
    }
    fn x_advance(&self, size: f32) -> f32 {
        self.0.advance * size
    }
    fn x_offset(&self, size: f32) -> f32 {
        self.0.x_offset * size
    }
    fn y_offset(&self, size: f32) -> f32 {
        self.0.y_offset * size
    }
    fn y_advance(&self, _size: f32) -> f32 {
        0.0
    }
    fn location(&self) -> Option<Location> {
        None
    }
}

/// Writes the PDF of `source`, laid out as `list`; `cancel` is checked for
/// every page. krilla serializes the whole document in its final step
/// (fonts, images, page streams), which cannot be interrupted.
pub(crate) fn write(
    list: &DisplayList,
    fonts: &FontRegistry,
    assets: &Assets,
    source: &Document,
    cancel: &CancelToken,
) -> Result<Vec<u8>, Error> {
    let mut document = PdfDocument::new_with(crate::standard::settings(&source.standards)?);
    document.set_metadata(crate::metadata::metadata(
        &source.meta,
        source.factur_x.as_ref(),
    ));
    let tagged = list.structure.is_some();
    let mut leaves = tags::Leaves::default();
    // Every anchor is a named destination, so `file.pdf#id` links from
    // other documents reach it too.
    let mut anchors = HashMap::with_capacity(list.anchors.len());
    for anchor in &list.anchors {
        let destination = NamedDestination::new(anchor.name.clone(), xyz(anchor.position));
        document
            .register_named_destination(destination.clone())
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate anchor at write time"))?;
        anchors.insert(anchor.name.as_str(), destination);
    }
    // PDF/UA needs an outline, even an empty one.
    if !list.outline.is_empty() || source.is_pdfua() {
        document.set_outline(outline(&list.outline));
    }
    // IR paths of attachments, drawn images and letterheads; krilla reports
    // their errors with a location, which is the index into this list plus
    // one.
    let attachment_paths: Vec<String> = (0..source.attachments.len())
        .map(|index| format!("attachments[{index}]"))
        .collect();
    let mut asset_paths: Vec<&str> = Vec::new();
    // krilla fonts of variable font instances, made once per render.
    let mut instances: HashMap<&FontInstance, krilla::text::Font> = HashMap::new();
    // PDF/A-3 requires a modification date of every attachment.
    let file_date = source
        .standards
        .iter()
        .any(|standard| standard.pdfa_part() == Some(3))
        .then_some(source.meta.creation_date.as_deref())
        .flatten();
    for (attachment, path) in source.attachments.iter().zip(&attachment_paths) {
        let data = assets
            .file(attachment.asset)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "attachment missing at write time"))?;
        asset_paths.push(path);
        let location = u64::try_from(asset_paths.len())
            .ok()
            .and_then(NonZeroU64::new);
        let file =
            crate::attachments::embedded_file(attachment, Arc::clone(data), file_date, location);
        document
            .embed_file(file)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate attachment name"))?;
    }
    for page in &list.pages {
        cancel.check()?;
        let mut settings = PageSettings::from_wh(page.width, page.height).ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                format!("invalid page size {} × {}", page.width, page.height),
            )
        })?;
        if let Some(label) = page.label {
            settings = settings.with_page_label(page_label(label));
        }
        let mut pdf_page = document.start_page_with(settings);
        let mut surface = pdf_page.surface();
        let mut marker = tags::Marker::new(&page.marks, page.width, page.height);
        for (index, item) in page.items.iter().enumerate() {
            if tagged {
                marker.before(index, &mut surface, &mut leaves);
            }
            match item {
                DisplayItem::Rect(rect) => draw_rect(&mut surface, rect),
                DisplayItem::Glyphs(run) => {
                    let missing = || Error::new(ErrorCode::Internal, "font missing at write time");
                    let font = if run.font.variation.is_default() {
                        fonts.face(run.font.id).ok_or_else(missing)?.pdf.clone()
                    } else if let Some(font) = instances.get(&run.font) {
                        font.clone()
                    } else {
                        let font = fonts.pdf_font(&run.font).ok_or_else(|| {
                            Error::new(
                                ErrorCode::UnsupportedFont,
                                format!(
                                    "font {} has no instance at the requested axis positions",
                                    run.font.id.index()
                                ),
                            )
                        })?;
                        instances.insert(&run.font, font.clone());
                        font
                    };
                    let glyphs: Vec<PdfGlyph<'_>> = run.glyphs.iter().map(PdfGlyph).collect();
                    surface.set_fill(Some(pdf_fill(run.fill)));
                    surface.draw_glyphs(
                        Point::from_xy(run.x, run.baseline),
                        &glyphs,
                        font,
                        &run.text,
                        run.size,
                        false,
                    );
                }
                DisplayItem::Image(image) => {
                    asset_paths.push(&image.path);
                    let location = u64::try_from(asset_paths.len())
                        .ok()
                        .and_then(NonZeroU64::new);
                    draw_image(&mut surface, image, assets, location)?;
                }
                DisplayItem::PdfPage(embedded) => {
                    asset_paths.push(&embedded.path);
                    let location = u64::try_from(asset_paths.len())
                        .ok()
                        .and_then(NonZeroU64::new);
                    draw_pdf_page(&mut surface, embedded, assets, location)?;
                }
            }
        }
        marker.end(&mut surface);
        surface.finish();
        for link in &page.links {
            if let Some(annotation) = link_annotation(link, &anchors) {
                if tagged {
                    let id = pdf_page.add_tagged_annotation(annotation);
                    leaves.annotation(link.key, id);
                } else {
                    pdf_page.add_annotation(annotation);
                }
            }
        }
        pdf_page.finish();
    }
    if let Some(structure) = &list.structure {
        document.set_tag_tree(tags::tag_tree(
            structure,
            leaves,
            source.meta.lang.as_deref(),
        ));
    }
    document.finish().map_err(|error| {
        let at = |location: &Option<Location>| {
            location
                .and_then(|location| usize::try_from(location.get()).ok())
                .and_then(|index| asset_paths.get(index.wrapping_sub(1)))
                .copied()
        };
        if let KrillaError::Validation(report) = &error {
            let errors: Vec<_> = report.iter().map(|(error, _)| error.clone()).collect();
            return crate::standard::violation_error(&errors, at);
        }
        let (code, path) = match &error {
            KrillaError::Font(..) => (ErrorCode::UnsupportedFont, None),
            KrillaError::Image(_, location, _)
            | KrillaError::SixteenBitImage(_, location)
            | KrillaError::Pdf(_, _, location) => (ErrorCode::UnsupportedImage, at(location)),
            _ => (ErrorCode::Internal, None),
        };
        let message = match &error {
            KrillaError::Image(_, _, message) => format!("the image cannot be decoded: {message}"),
            KrillaError::Pdf(_, error, _) => {
                format!("the letterhead PDF cannot be embedded: {error}")
            }
            _ => format!("PDF serialization failed: {error:?}"),
        };
        let error = Error::new(code, message);
        match path {
            Some(path) => error.at(path),
            None => error,
        }
    })
}

/// 8-bit DeviceRGB, like the colors of a browser's PDF output.
fn pdf_fill(fill: Fill) -> PdfFill {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    PdfFill {
        paint: rgb::Color::new(channel(fill.r), channel(fill.g), channel(fill.b)).into(),
        opacity: NormalizedF32::new(fill.opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn draw_rect(surface: &mut Surface<'_>, rect: &FilledRect) {
    // Empty or invalid rectangles draw nothing.
    let Some(bounds) = Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) else {
        return;
    };
    let mut builder = PathBuilder::new();
    builder.push_rect(bounds);
    if let Some(path) = builder.finish() {
        surface.set_fill(Some(pdf_fill(rect.fill)));
        surface.draw_path(&path);
    }
}

fn draw_image(
    surface: &mut Surface<'_>,
    item: &ImageItem,
    assets: &Assets,
    location: Option<Location>,
) -> Result<(), Error> {
    let raster = assets.raster(item.asset);
    let svg = assets.svg(item.asset);
    if raster.is_none() && svg.is_none() {
        return Err(Error::new(
            ErrorCode::Internal,
            "image missing at write time",
        ));
    }
    // Images too small to see draw nothing.
    let Some(size) = Size::from_wh(item.width, item.height) else {
        return Ok(());
    };
    let clip = item.clip.as_ref().and_then(|clip| {
        let bounds = Rect::from_xywh(clip.x, clip.y, clip.width, clip.height)?;
        let mut builder = PathBuilder::new();
        builder.push_rect(bounds);
        builder.finish()
    });
    if let Some(clip) = &clip {
        surface.push_clip_path(clip, &FillRule::NonZero);
    }
    if let Some(location) = location {
        surface.set_location(location);
    }
    surface.push_transform(&Transform::from_translate(item.x, item.y));
    if let Some(image) = raster {
        surface.draw_image(image.pdf.clone(), size);
    } else if let Some(svg) = svg {
        // krilla-svg scales the SVG's natural size to `size` and clips to it.
        surface.draw_svg(&svg.tree, size, SvgSettings::default());
    }
    surface.pop();
    surface.reset_location();
    if clip.is_some() {
        surface.pop();
    }
    Ok(())
}

fn draw_pdf_page(
    surface: &mut Surface<'_>,
    item: &PdfPageItem,
    assets: &Assets,
    location: Option<Location>,
) -> Result<(), Error> {
    let pdf = assets
        .pdf(item.asset)
        .ok_or_else(|| Error::new(ErrorCode::Internal, "letterhead missing at write time"))?;
    let (Some(size), Ok(page)) = (
        Size::from_wh(item.width, item.height),
        usize::try_from(item.page),
    ) else {
        return Ok(());
    };
    if let Some(location) = location {
        surface.set_location(location);
    }
    surface.push_transform(&Transform::from_translate(item.x, item.y));
    surface.draw_pdf_page(&pdf.document, size, page);
    surface.pop();
    surface.reset_location();
    Ok(())
}

fn xyz(position: Position) -> XyzDestination {
    XyzDestination::new(position.page, Point::from_xy(position.x, position.y))
}

/// A link annotation over `link`; `None` for an area too small to click and
/// for a link to a node that is not drawn (`display: none`).
fn link_annotation(
    link: &LinkArea,
    anchors: &HashMap<&str, NamedDestination>,
) -> Option<Annotation> {
    let rect = Rect::from_xywh(link.x, link.y, link.width, link.height)?;
    let target = match &link.target {
        LinkTarget::Uri(uri) => Target::Action(Action::Link(LinkAction::new(uri.clone()))),
        LinkTarget::Anchor(name) => {
            Target::Destination(Destination::Named(anchors.get(name.as_str())?.clone()))
        }
    };
    Some(Annotation::new_link(
        LinkAnnotation::new(rect, target),
        link.alt.clone(),
    ))
}

/// Nests the flat outline: an entry is a child of the closest earlier entry
/// with a lower level.
fn outline(entries: &[OutlineEntry]) -> Outline {
    fn attach(outline: &mut Outline, open: &mut [(u8, OutlineNode)], node: OutlineNode) {
        match open.last_mut() {
            Some((_, parent)) => parent.push_child(node),
            None => outline.push_child(node),
        }
    }
    let mut outline = Outline::new();
    // Entries that may still get children, from the top level down.
    let mut open: Vec<(u8, OutlineNode)> = Vec::new();
    for entry in entries {
        while let Some((level, _)) = open.last()
            && *level >= entry.level
        {
            if let Some((_, node)) = open.pop() {
                attach(&mut outline, &mut open, node);
            }
        }
        open.push((
            entry.level,
            OutlineNode::new(entry.title.clone(), xyz(entry.position)),
        ));
    }
    while let Some((_, node)) = open.pop() {
        attach(&mut outline, &mut open, node);
    }
    outline
}

/// A page label as krilla writes it into `/PageLabels`.
fn page_label(label: PageLabel) -> PdfPageLabel {
    let style = match label.style {
        PageNumberFormat::Decimal => NumberingStyle::Arabic,
        PageNumberFormat::LowerRoman => NumberingStyle::LowerRoman,
        PageNumberFormat::UpperRoman => NumberingStyle::UpperRoman,
        PageNumberFormat::LowerAlpha => NumberingStyle::LowerAlpha,
        PageNumberFormat::UpperAlpha => NumberingStyle::UpperAlpha,
    };
    let number = u32::try_from(label.number).ok().and_then(NonZeroU32::new);
    PdfPageLabel::new(Some(style), None, number)
}
