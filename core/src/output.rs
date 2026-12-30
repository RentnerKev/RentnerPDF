//! Writes a display list as a PDF (D-20). The PDF output derives ToUnicode and
//! ActualText from each glyph's text range (and marks right-to-left words as
//! `/ReversedChars`), subsets the embedded fonts (a variable font instance
//! is a font of its own, instanced while subsetting), draws color glyphs as
//! Type 3 glyphs and embeds each image once, however often it is drawn; SVGs
//! are drawn from their vector drawings (`vector`), with their text as real
//! text in the engine's fonts. Anchors
//! become named destinations, links become link annotations and the outline
//! becomes bookmarks. A document with a standard is validated by the PDF
//! output while it is written (see [`crate::standard`]); attachments become
//! embedded files. Tagged documents (`tags`) get marked content, tagged
//! link annotations and the structure tree. In a document with a standard,
//! letterheads are drawn again with the output's drawing API (`letterhead`, with
//! the `letterhead-redraw` feature) instead of embedded, because it
//! cannot validate embedded pages; without the feature, reading the assets
//! refuses them.

mod forms;
mod geom;
#[cfg(feature = "letterhead-redraw")]
mod letterhead;
mod notes;
mod svg_glyph;
mod tags;
mod vector;

#[cfg(any(feature = "viewer", feature = "live-preview"))]
pub(crate) use vector::build as vector_path;
#[cfg(feature = "live-preview")]
pub(crate) use {forms::placements as field_placements, svg_glyph::SvgGlyphs};

use std::collections::HashMap;
use std::num::{NonZeroU32, NonZeroU64};
use std::ops::Range;
use std::sync::Arc;

use crate::fonts::sfnt::GlyphId;
use crate::pdf::Document as PdfDocument;
use crate::pdf::Error as PdfError;
use crate::pdf::NormalizedF32;
use crate::pdf::action::LinkAction;
use crate::pdf::annotation::{Annotation, LinkAnnotation, Target};
use crate::pdf::destination::{Destination, NamedDestination, XyzDestination};
use crate::pdf::outline::{Outline, OutlineNode};
use crate::pdf::text::Font;
use crate::pdf::{Fill as PdfFill, FillRule, LineJoin, Pattern, Stroke, StrokeDash};
use crate::pdf::{Location, Surface};
use crate::pdf::{NumberingStyle, PageLabel as PdfPageLabel, PageSettings};

use crate::assets::Assets;
use crate::buffers::Buffers;
use crate::diagnostic::ImageDiagnostic;
use crate::display::{
    Affine, Clip, ContentKey, DisplayItem, DisplayPage, Fill, FilledRect, GlyphRunRef, ImageItem,
    LinkArea, LinkTarget, OutlineEntry, PageLabel, PdfPageItem, Position, StrokedPath, TiledImage,
};
use crate::error::{Error, ErrorCode};
use crate::forms::Placed;
use crate::ir::{
    Attachment, Document, FacturX, FormField, InitialView, Meta, PageNumberFormat, Standard,
};
use crate::layout::Prepared;
use crate::parallel::Parallel;
use crate::text::{ShapedGlyph, TextContext, Typesetter};

use self::geom::{Rect, Size};

impl crate::pdf::text::Glyph for ShapedGlyph {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(u32::from(self.id))
    }
    fn text_range(&self) -> Range<usize> {
        self.text()
    }
    fn x_advance(&self, size: f32) -> f32 {
        self.advance * size
    }
    fn x_offset(&self, size: f32) -> f32 {
        self.x_offset * size
    }
    fn y_offset(&self, size: f32) -> f32 {
        self.y_offset * size
    }
    fn y_advance(&self, _size: f32) -> f32 {
        0.0
    }
    fn location(&self) -> Option<Location> {
        None
    }
}

/// The document fields used after layout. Moving them out releases all
/// source pages and table data before the first PDF page is opened.
pub(crate) struct WriteDocInfo {
    meta: Meta,
    standards: Vec<Standard>,
    factur_x: Option<FacturX>,
    attachments: Vec<Attachment>,
    form_fields: Vec<FormField>,
    tagged: bool,
    initial_view: Option<InitialView>,
}

impl From<Document> for WriteDocInfo {
    fn from(document: Document) -> Self {
        let tagged = document.is_tagged();
        Self {
            meta: document.meta,
            standards: document.standards,
            factur_x: document.factur_x,
            attachments: document.attachments,
            form_fields: document.form_fields,
            tagged,
            initial_view: document.initial_view,
        }
    }
}

/// Writes the PDF of `source`, laid out as `list`; `cancel` is checked and
/// `progress` reported for every page. The PDF output serializes the whole
/// document in its final step (fonts, images, page streams), which cannot be
/// interrupted.
pub(crate) fn write(
    mut list: Prepared,
    text: TextContext<'_>,
    parallel: Parallel<'_>,
    assets: &Assets,
    source: &WriteDocInfo,
    buffers: &Arc<Buffers>,
    mut image_diagnostics: Option<&mut Vec<ImageDiagnostic>>,
) -> Result<Vec<u8>, Error> {
    let TextContext {
        fonts,
        limits,
        cancel,
        progress,
        ..
    } = text;
    let page_count = list.page_count();
    let mut settings = crate::standard::settings(&source.standards)?;
    settings.enable_tagging = source.tagged;
    settings.xmp_metadata = !source.standards.is_empty()
        || !source.meta.xmp.is_empty()
        || source.factur_x.is_some()
        || source.meta.creation_date.is_some()
        || source.meta.modification_date.is_some();
    let version = settings.pdf_version();
    let mut fields = match forms::placements(&source.form_fields, list.page_count(), |index| {
        list.page_size(index)
    }) {
        Ok(fields) => fields.into_iter().peekable(),
        Err(error) => {
            // Layout/field errors take precedence over invalid form geometry.
            list.paint(text, |_, _| {})?;
            return Err(error);
        }
    };
    let mut form = forms::Fields::default();
    let mut form_tags = Vec::new();
    let mut form_typesetter = None;
    let svg_glyphs = svg_glyph::Scope::new(fonts, assets, limits, cancel);
    if svg_glyphs.is_some() {
        settings.render_svg_glyph_fn = svg_glyph::render;
    }
    let mut document = PdfDocument::new_with(settings);
    document.set_buffers(Arc::clone(buffers));
    const PAGE_COMPRESS_BATCH: usize = 16;
    let deferred_compression = parallel.is_enabled() && list.page_count() >= 4;
    if deferred_compression {
        document.enable_deferred_page_compression();
    }
    let compress = |streams| {
        parallel.map_expensive(&Arc::new(streams), |stream: &Arc<Vec<u8>>| {
            crate::deflate::encode_zlib(stream)
        })
    };
    let mut pending_pages = 0_usize;
    document.set_metadata(crate::metadata::metadata(
        &source.meta,
        source.factur_x.as_ref(),
    ));
    if let Some(view) = &source.initial_view {
        document.set_opening_view(crate::view::opening(view, version));
    }
    let tagged = source.tagged;
    let mut leaves = tags::Leaves::default();
    // Every anchor is a named destination, so `file.pdf#id` links from
    // other documents reach it too.
    let mut links = LinkAnnotations::default();
    links.anchors.reserve(list.anchors.len());
    for anchor in std::mem::take(&mut list.anchors) {
        let explicit = xyz(anchor.position);
        let named = NamedDestination::new(anchor.name.clone(), explicit.clone());
        document
            .register_named_destination(named.clone())
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate anchor at write time"))?;
        links
            .anchors
            .insert(anchor.name, AnchorTarget { named, explicit });
    }
    // PDF/UA needs an outline, even an empty one.
    if !list.outline.is_empty() || source.standards.contains(&Standard::PdfUa1) {
        document.set_outline(outline(&list.outline));
    }
    // IR paths of attachments, drawn images and letterheads; the PDF output reports
    // their errors with a location, which is the index into this list plus
    // one.
    let mut asset_paths = Vec::new();
    // PDF fonts of variable font instances, made once per render.
    let mut pdf_fonts = vector::Fonts::new(fonts);
    // Asset slots are already visited in index order for both lookups.
    let mut svg_counts: Vec<_> = assets
        .svgs()
        .filter(|(_, svg)| vector::can_reuse(svg))
        .map(|(index, _)| (index, 0))
        .collect();
    list.svg_placements(&mut svg_counts, cancel)?;
    // Counts only determine eligibility. Forms and their resources are first
    // registered when the normal page painter reaches that placement.
    let mut svg_forms: Vec<_> = svg_counts
        .into_iter()
        .filter_map(|(index, count)| (count >= 2).then_some((index, None)))
        .collect();
    // Letterhead pages redrawn for the document's standard, once per page.
    let standard = source.standards.first().map(|standard| standard.as_str());
    #[cfg(feature = "letterhead-redraw")]
    let mut letterheads = letterhead::Letterheads::default();
    // PDF/A-3 requires a modification date of every attachment; PDF/A-4
    // gets one too.
    let file_date = source
        .standards
        .iter()
        .any(|standard| matches!(standard.pdfa_part(), Some(3 | 4)))
        .then_some(source.meta.creation_date.as_deref())
        .flatten();
    let invoice = source.factur_x.as_ref().map(crate::ir::FacturX::file_name);
    for (index, attachment) in source.attachments.iter().enumerate() {
        let data = assets
            .file(attachment.asset)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "attachment missing at write time"))?;
        let location = location_for(&mut asset_paths, format!("attachments[{index}]"));
        let file = crate::attachments::embedded_file(
            attachment,
            Arc::clone(data),
            file_date,
            invoice == Some(attachment.name.as_str()),
            location,
        );
        document
            .embed_file(file)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate attachment name"))?;
    }
    let mut write_page = |page_index: usize, page: &DisplayPage| -> Result<(), Error> {
        cancel.check()?;
        let mut settings = PageSettings::from_wh(f64::from(page.width), f64::from(page.height))
            .ok_or_else(|| {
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
        // Clips, opacity groups and transforms pushed and not popped yet.
        let mut scopes = 0_usize;
        for (index, item) in page.items.iter().enumerate() {
            let boundary = matches!(
                item,
                DisplayItem::PushClip(_)
                    | DisplayItem::PopClip
                    | DisplayItem::PushOpacity(_)
                    | DisplayItem::PopOpacity
                    | DisplayItem::PushTransform(_)
                    | DisplayItem::PopTransform
            );
            if tagged {
                marker.before(index, boundary, &mut surface, &mut leaves);
            }
            match item {
                DisplayItem::Rect(rect) => draw_rect(&mut surface, rect),
                DisplayItem::Path(item) => {
                    if let Some(path) = vector::build(&item.path) {
                        let mut fill = pdf_fill(item.fill);
                        fill.rule = vector::fill_rule(item.rule);
                        surface.set_fill(Some(fill));
                        surface.draw_path(&path);
                    }
                }
                DisplayItem::Gradient(item) => vector::draw_gradient(&mut surface, item),
                DisplayItem::Shadow(item) => vector::draw_shadow(&mut surface, item),
                DisplayItem::Stroke(item) => draw_stroke(&mut surface, item),
                DisplayItem::PushClip(path) => {
                    match vector::build(path) {
                        Some(path) => surface.push_clip_path(&path, &FillRule::NonZero),
                        // Nothing is visible inside a clip without area.
                        None => surface.push_opacity(NormalizedF32::ZERO),
                    }
                    scopes += 1;
                }
                DisplayItem::PushOpacity(opacity) => {
                    surface.push_opacity(vector::normalized(*opacity));
                    scopes += 1;
                }
                DisplayItem::PushTransform(Affine([a, b, c, d, e, f])) => {
                    surface.push_transform(&geom::transform(*a, *b, *c, *d, *e, *f));
                    scopes += 1;
                }
                DisplayItem::PopClip | DisplayItem::PopOpacity | DisplayItem::PopTransform => {
                    if scopes > 0 {
                        surface.pop();
                        scopes -= 1;
                    }
                }
                DisplayItem::Glyphs(run) => {
                    let run = page.glyphs.get(run);
                    draw_glyph_run(&mut surface, &run, pdf_fonts.get(run.font)?);
                }
                DisplayItem::Image(image) => {
                    let location = location_for(&mut asset_paths, image.path.clone());
                    let form = svg_forms
                        .binary_search_by_key(&image.asset, |(asset, _)| *asset)
                        .ok()
                        .map(|index| &mut svg_forms[index].1);
                    let mut diagnostics =
                        image_diagnostics
                            .as_deref_mut()
                            .map(|output| RasterDiagnostics {
                                page_index,
                                path: &image.path,
                                output,
                            });
                    draw_image(
                        &mut surface,
                        image,
                        assets,
                        location,
                        &mut pdf_fonts,
                        form,
                        diagnostics.as_mut(),
                    )?;
                }
                DisplayItem::Tiles(tiles) => {
                    let image = &tiles.image;
                    let location = location_for(&mut asset_paths, image.path.clone());
                    let form = svg_forms
                        .binary_search_by_key(&image.asset, |(asset, _)| *asset)
                        .ok()
                        .map(|index| &mut svg_forms[index].1);
                    let mut diagnostics =
                        image_diagnostics
                            .as_deref_mut()
                            .map(|output| RasterDiagnostics {
                                page_index,
                                path: &image.path,
                                output,
                            });
                    draw_tiles(
                        &mut surface,
                        tiles,
                        assets,
                        location,
                        &mut pdf_fonts,
                        form,
                        diagnostics.as_mut(),
                    )?;
                }
                DisplayItem::PdfPage(embedded) => {
                    let location = location_for(&mut asset_paths, embedded.path.clone());
                    match standard {
                        #[cfg(feature = "letterhead-redraw")]
                        Some(standard) => letterheads.draw(
                            &mut surface,
                            embedded,
                            assets,
                            standard,
                            location,
                            cancel,
                        )?,
                        // Refused while the assets were read.
                        #[cfg(not(feature = "letterhead-redraw"))]
                        Some(_) => {
                            return Err(Error::new(
                                ErrorCode::Internal,
                                "a letterhead in a document with a standard was not refused",
                            ));
                        }
                        None => draw_pdf_page(&mut surface, embedded, assets, location)?,
                    }
                }
            }
        }
        marker.end(&mut surface);
        for _ in 0..scopes {
            surface.pop();
        }
        let mut widgets = Vec::new();
        let placed = std::iter::from_fn(|| fields.next_if(|(index, _)| *index == page_index));
        let placed = placed.map(|(_, field)| Placed::framed(field));
        for field in page.fields.iter().map(Placed::styled).chain(placed) {
            cancel.check()?;
            let typesetter = form_typesetter.get_or_insert_with(|| Typesetter::new(text));
            widgets.push(forms::widget(
                &field,
                &mut surface,
                typesetter,
                &mut pdf_fonts,
            )?);
        }
        let mut notes = Vec::with_capacity(page.notes.len());
        for area in &page.notes {
            cancel.check()?;
            notes.push((
                area.key,
                notes::annotation(area, &mut surface, &mut pdf_fonts)?,
            ));
        }
        surface.finish();
        for link in &page.links {
            if let Some(annotation) = links.annotation(link) {
                if tagged {
                    let id = pdf_page.add_tagged_annotation(annotation);
                    leaves.annotation(link.key, id);
                } else {
                    pdf_page.add_annotation(annotation);
                }
            }
        }
        for (key, note) in notes {
            if tagged {
                let id = pdf_page.add_tagged_annotation(note);
                leaves.annotation(key, id);
            } else {
                pdf_page.add_annotation(note);
            }
        }
        for widget in widgets {
            let (key, label) = (widget.key, widget.label().to_owned());
            let id = form.attach(&mut pdf_page, widget);
            match key {
                _ if !tagged => {}
                Some(key) => leaves.annotation(key, id),
                None => form_tags.push((id, label)),
            }
        }
        pdf_page.finish();
        if deferred_compression {
            pending_pages += 1;
            if pending_pages >= PAGE_COMPRESS_BATCH {
                cancel.check()?;
                document.compress_pending_pages(compress);
                pending_pages = 0;
            }
        }
        Ok(())
    };
    let mut write_result = Ok(());
    progress.written(0, page_count);
    let structure = list.paint(text, |index, page| {
        if write_result.is_ok() {
            write_result = write_page(index, page);
            if write_result.is_ok() {
                progress.written(index + 1, page_count);
            }
        }
    })?;
    write_result?;
    // The last page may have been cancelled after its check, for example by
    // the sink of its report: from here on, the render cannot stop.
    cancel.check()?;
    if deferred_compression && pending_pages > 0 {
        document.compress_pending_pages(compress);
    }
    if let Some(structure) = &structure {
        let mut tree = tags::tag_tree(structure, leaves, source.meta.lang.as_deref());
        for (id, label) in form_tags {
            tree.push(crate::pdf::tagging::TagGroup::with_children(
                crate::pdf::tagging::Tag::Form.with_alt_text(Some(label)),
                vec![crate::pdf::tagging::Node::Leaf(id)],
            ));
        }
        document.set_tag_tree(tree);
    }
    if let Some(fields) = form.into_tree() {
        document.set_field_tree(fields);
    }
    progress.finishing(page_count);
    // Never `finish_relaxed`: it writes the PDF without the conformance
    // metadata of a failed standard. A requested standard is met, or the
    // render fails with the violation.
    let result = document.finish().map_err(|error| {
        let at = |location: &Option<Location>| {
            location
                .and_then(|location| usize::try_from(location.get()).ok())
                .and_then(|index| asset_paths.get(index.wrapping_sub(1)))
                .map(String::as_str)
        };
        if let PdfError::Validation(report) = &error {
            return crate::standard::violation_error(report.first().map(|(error, _)| error), at);
        }
        let (code, path) = match &error {
            PdfError::Font(..) => (ErrorCode::UnsupportedFont, None),
            PdfError::Image(_, location, _)
            | PdfError::SixteenBitImage(_, location)
            | PdfError::Pdf(_, _, location) => (ErrorCode::UnsupportedImage, at(location)),
            _ => (ErrorCode::Internal, None),
        };
        let message = match &error {
            PdfError::Image(_, _, message) => format!("the image cannot be decoded: {message}"),
            PdfError::Pdf(_, error, _) => {
                format!("the letterhead PDF cannot be embedded: {error}")
            }
            // A bug in the writer's use: a repeated tag identifier or marked
            // content that was not closed. The message names it.
            PdfError::Usage(_)
            | PdfError::DuplicateNamedDestination(_)
            | PdfError::DuplicateTagId(..)
            | PdfError::UnknownTagId(..)
            | PdfError::StandardFont(_) => format!("PDF serialization failed: {error}"),
            _ => format!("PDF serialization failed: {error:?}"),
        };
        let error = Error::new(code, message);
        match path {
            Some(path) => error.at(path),
            None => error,
        }
    });
    if let Some(svg_glyphs) = &svg_glyphs {
        svg_glyphs.check()?;
    }
    result
}

/// Records the IR path of an asset the PDF output may report an error for; its
/// location is the index into `asset_paths` plus one.
fn location_for(asset_paths: &mut Vec<String>, path: String) -> Option<NonZeroU64> {
    asset_paths.push(path);
    u64::try_from(asset_paths.len())
        .ok()
        .and_then(NonZeroU64::new)
}

/// 8-bit DeviceRGB, like the colors of a browser's PDF output.
fn pdf_fill(fill: Fill) -> PdfFill {
    PdfFill {
        paint: vector::color([fill.r, fill.g, fill.b]).into(),
        opacity: vector::normalized(fill.opacity),
        rule: FillRule::NonZero,
    }
}

fn draw_glyph_run(surface: &mut Surface<'_>, run: &GlyphRunRef<'_>, font: Font) {
    let bold = run.synthesis.weight();
    let oblique = run.synthesis.style();
    let mut fill = pdf_fill(run.fill);
    let grouped = bold && fill.opacity != NormalizedF32::ONE;
    if grouped {
        // Blend the fill and stroke as one shape at the text color's opacity.
        surface.push_opacity(fill.opacity);
        fill.opacity = NormalizedF32::ONE;
    }
    if oblique {
        // tan(14°), with the tops shifting right and the baseline fixed.
        const SHEAR: f32 = 0.249_328;
        surface.push_transform(&geom::transform(
            1.0,
            0.0,
            -SHEAR,
            1.0,
            SHEAR * run.baseline,
            0.0,
        ));
    }
    if bold {
        surface.set_stroke(Some(Stroke {
            paint: fill.paint.clone(),
            width: run.size / 32.0,
            line_join: LineJoin::Round,
            ..Stroke::default()
        }));
    }
    surface.set_fill(Some(fill));
    surface.draw_glyphs(
        geom::point(run.x, run.baseline),
        run.glyphs,
        font,
        run.text,
        run.size,
        false,
    );
    if bold {
        surface.set_stroke(None);
    }
    if oblique {
        surface.pop();
    }
    if grouped {
        surface.pop();
    }
}

fn draw_rect(surface: &mut Surface<'_>, rect: &FilledRect) {
    // Empty or invalid rectangles draw nothing.
    let Some(bounds) = Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) else {
        return;
    };
    surface.set_fill(Some(pdf_fill(rect.fill)));
    surface.draw_rect(bounds.to_pdf());
}

fn draw_stroke(surface: &mut Surface<'_>, item: &StrokedPath) {
    let Some(path) = vector::build(&item.path) else {
        return;
    };
    let fill = pdf_fill(item.fill);
    surface.set_fill(None);
    surface.set_stroke(Some(Stroke {
        paint: fill.paint,
        width: item.width,
        miter_limit: 4.0,
        line_cap: vector::line_cap(item.cap),
        line_join: LineJoin::Miter,
        opacity: fill.opacity,
        dash: item.dash.as_ref().map(|(array, offset)| StrokeDash {
            array: array.clone(),
            offset: *offset,
        }),
    }));
    surface.draw_path(&path);
    surface.set_stroke(None);
}

fn draw_image(
    surface: &mut Surface<'_>,
    item: &ImageItem,
    assets: &Assets,
    location: Option<Location>,
    fonts: &mut vector::Fonts<'_>,
    form: Option<&mut Option<crate::pdf::Graphic>>,
    diagnostics: Option<&mut RasterDiagnostics<'_>>,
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
        bounds.path()
    });
    if let Some(clip) = &clip {
        surface.push_clip_path(clip, &FillRule::NonZero);
    }
    if let Some(location) = location {
        surface.set_location(location);
    }
    surface.push_transform(&geom::translate(item.x, item.y));
    let drawn = match (raster, svg) {
        (Some(image), _) => {
            if let Some(diagnostics) = diagnostics {
                diagnostics.record(surface, &image.pdf, size);
            }
            surface.draw_image(image.pdf.clone(), size.to_pdf());
            Ok(())
        }
        // Scaled from its natural size to `size` and clipped to it.
        (None, Some(svg)) => vector::draw_svg(surface, svg, size, fonts, form, diagnostics),
        (None, None) => Ok(()),
    };
    surface.pop();
    surface.reset_location();
    if clip.is_some() {
        surface.pop();
    }
    drawn
}

/// Fills the area of `tiles` with a pattern whose cell is one image. The
/// image itself is in the PDF only once.
fn draw_tiles(
    surface: &mut Surface<'_>,
    tiles: &TiledImage,
    assets: &Assets,
    location: Option<Location>,
    fonts: &mut vector::Fonts<'_>,
    form: Option<&mut Option<crate::pdf::Graphic>>,
    diagnostics: Option<&mut RasterDiagnostics<'_>>,
) -> Result<(), Error> {
    let Clip {
        x,
        y,
        width,
        height,
    } = tiles.area;
    let Some(area) = Rect::from_xywh(x, y, width, height) else {
        return Ok(());
    };
    let start = tiles.cell();
    let mut image = tiles.image.clone();
    image.x -= start.x;
    image.y -= start.y;
    if let Some(clip) = &mut image.clip {
        (clip.x, clip.y) = (0.0, 0.0);
    }
    let mut builder = surface.stream_builder();
    let mut cell = builder.surface();
    let drawn = draw_image(
        &mut cell,
        &image,
        assets,
        location,
        fonts,
        form,
        diagnostics,
    );
    cell.finish();
    let stream = builder.finish();
    drawn?;
    let [step_x, step_y] = tiles.step;
    surface.set_fill(Some(PdfFill {
        paint: Pattern {
            stream,
            transform: geom::translate(start.x, start.y),
            width: step_x,
            height: step_y,
        }
        .into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    surface.draw_rect(area.to_pdf());
    Ok(())
}

struct RasterDiagnostics<'a> {
    page_index: usize,
    path: &'a str,
    output: &'a mut Vec<ImageDiagnostic>,
}

impl RasterDiagnostics<'_> {
    fn record(&mut self, surface: &Surface<'_>, image: &crate::pdf::image::Image, size: Size) {
        let transform = surface.ctm();
        let [sx, ky, kx, sy, _, _] = transform.as_coeffs();
        let axis_scale = |x: f64, y: f64| (x * x + y * y).sqrt();
        let scale_x = axis_scale(sx, ky);
        let scale_y = axis_scale(kx, sy);
        self.output.extend(ImageDiagnostic::from_image(
            self.page_index,
            self.path,
            image,
            (
                f64::from(size.width()) * scale_x,
                f64::from(size.height()) * scale_y,
            ),
        ));
    }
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
    surface.push_transform(&geom::translate(item.x, item.y));
    surface.draw_pdf_page(&pdf.document, size.to_pdf(), page);
    surface.pop();
    surface.reset_location();
    Ok(())
}

fn xyz(position: Position) -> XyzDestination {
    XyzDestination::new(position.page, geom::point(position.x, position.y))
}

struct AnchorTarget {
    named: NamedDestination,
    explicit: XyzDestination,
}

#[derive(Default)]
struct LinkAnnotations {
    anchors: HashMap<String, AnchorTarget>,
    /// Resolve or hash the target only once per logical inline link.
    inline: HashMap<ContentKey, Option<Target>>,
}

impl LinkAnnotations {
    /// A link annotation over `link`; `None` for an area too small to click
    /// or a link to a node that is not drawn (`display: none`).
    fn annotation(&mut self, link: &LinkArea) -> Option<Annotation> {
        let rect = Rect::from_xywh(link.x, link.y, link.width, link.height)?;
        let inline = matches!(link.key, ContentKey::Inline { .. });
        let anchors = &self.anchors;
        let target = || {
            let target = match &link.target {
                LinkTarget::Uri(uri) => {
                    let uri = crate::navigation::ascii_uri(uri);
                    Target::Uri(LinkAction::from_shared_uri(uri))
                }
                LinkTarget::Anchor(name) => {
                    let anchor = anchors.get(name.as_ref())?;
                    // The PDF output interns explicit destinations. The named anchor
                    // also stays registered for links from other documents.
                    let destination = if inline {
                        Destination::Xyz(anchor.explicit.clone())
                    } else {
                        Destination::Named(anchor.named.clone())
                    };
                    Target::Destination(destination)
                }
            };
            Some(target)
        };
        let target = if inline {
            self.inline.entry(link.key).or_insert_with(target).clone()
        } else {
            target()
        }?;
        let mut annotation = LinkAnnotation::new(rect.to_pdf(), target);
        if inline {
            annotation = annotation.with_shared_uri_action();
        }
        Some(Annotation::new_link(annotation, link.alt.clone()))
    }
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

/// A page label as the PDF output writes it into `/PageLabels`.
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
