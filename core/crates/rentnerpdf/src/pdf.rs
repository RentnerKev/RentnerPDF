//! Writes a display list with krilla (D-20). krilla derives ToUnicode and
//! ActualText from each glyph's text range (and marks right-to-left words as
//! `/ReversedChars`), subsets the embedded fonts (a variable font instance
//! is a font of its own, instanced while subsetting), draws color glyphs as
//! Type 3 glyphs and embeds each image once, however often it is drawn; SVGs
//! are drawn from their vector drawings (`vector`), with their text as real
//! text in the engine's fonts. Anchors
//! become named destinations, links become link annotations and the outline
//! becomes bookmarks. A document with a standard is validated by krilla
//! while it is written (see [`crate::standard`]); attachments become
//! embedded files. Tagged documents (`tags`) get marked content, tagged
//! link annotations and the structure tree. In a document with a standard,
//! letterheads are drawn again with krilla's drawing API (`letterhead`, with
//! the `letterhead-redraw` feature) instead of embedded, because krilla
//! cannot validate embedded pages; without the feature, reading the assets
//! refuses them.

mod forms;
#[cfg(feature = "letterhead-redraw")]
mod letterhead;
mod svg_glyph;
mod tags;
mod vector;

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
use krilla::paint::{Fill as PdfFill, FillRule, LineJoin, Stroke, StrokeDash};
use krilla::surface::{Location, Surface};
use krilla::text::{Font, GlyphId};

use crate::assets::Assets;
use crate::display::{
    DisplayItem, DisplayPage, Fill, FilledRect, GlyphRunRef, ImageItem, LinkArea, LinkTarget,
    OutlineEntry, PageLabel, PdfPageItem, Position, StrokedPath,
};
use crate::error::{Error, ErrorCode};
use crate::ir::{Attachment, Document, FacturX, FormField, Meta, PageNumberFormat, Standard};
use crate::layout::Prepared;
use crate::text::{ShapedGlyph, TextContext, Typesetter};

impl krilla::text::Glyph for ShapedGlyph {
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
        }
    }
}

/// Writes the PDF of `source`, laid out as `list`; `cancel` is checked for
/// every page. krilla serializes the whole document in its final step
/// (fonts, images, page streams), which cannot be interrupted.
pub(crate) fn write(
    mut list: Prepared,
    text: TextContext<'_>,
    assets: &Assets,
    source: &WriteDocInfo,
) -> Result<Vec<u8>, Error> {
    let TextContext {
        fonts,
        limits,
        cancel,
        ..
    } = text;
    let mut settings = crate::standard::settings(&source.standards)?;
    settings.enable_tagging = source.tagged;
    settings.xmp_metadata = !source.standards.is_empty()
        || !source.meta.xmp.is_empty()
        || source.factur_x.is_some()
        || source.meta.creation_date.is_some();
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
    let mut field_tree = krilla::form::FieldTree::new();
    let mut form_tags = Vec::new();
    let mut form_typesetter = None;
    let svg_glyphs = svg_glyph::Scope::new(fonts, assets, limits, cancel);
    if svg_glyphs.is_some() {
        settings.render_svg_glyph_fn = svg_glyph::render;
    }
    let mut document = PdfDocument::new_with(settings);
    document.set_metadata(crate::metadata::metadata(
        &source.meta,
        source.factur_x.as_ref(),
    ));
    let tagged = source.tagged;
    let mut leaves = tags::Leaves::default();
    // Every anchor is a named destination, so `file.pdf#id` links from
    // other documents reach it too.
    let mut anchors = HashMap::with_capacity(list.anchors.len());
    for anchor in std::mem::take(&mut list.anchors) {
        let destination = NamedDestination::new(anchor.name.clone(), xyz(anchor.position));
        document
            .register_named_destination(destination.clone())
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate anchor at write time"))?;
        anchors.insert(anchor.name, destination);
    }
    // PDF/UA needs an outline, even an empty one.
    if !list.outline.is_empty() || source.standards.contains(&Standard::PdfUa1) {
        document.set_outline(outline(&list.outline));
    }
    // IR paths of attachments, drawn images and letterheads; krilla reports
    // their errors with a location, which is the index into this list plus
    // one.
    let mut asset_paths = Vec::new();
    // krilla fonts of variable font instances, made once per render.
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
    for (index, attachment) in source.attachments.iter().enumerate() {
        let data = assets
            .file(attachment.asset)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "attachment missing at write time"))?;
        asset_paths.push(format!("attachments[{index}]"));
        let location = u64::try_from(asset_paths.len())
            .ok()
            .and_then(NonZeroU64::new);
        let file =
            crate::attachments::embedded_file(attachment, Arc::clone(data), file_date, location);
        document
            .embed_file(file)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "duplicate attachment name"))?;
    }
    let mut write_page = |page_index: usize, page: &DisplayPage| -> Result<(), Error> {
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
        // Clips pushed and not popped yet.
        let mut clips = 0_usize;
        for (index, item) in page.items.iter().enumerate() {
            let boundary = matches!(item, DisplayItem::PushClip(_) | DisplayItem::PopClip);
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
                DisplayItem::Stroke(item) => draw_stroke(&mut surface, item),
                DisplayItem::PushClip(path) => {
                    match vector::build(path) {
                        Some(path) => surface.push_clip_path(&path, &FillRule::NonZero),
                        // Nothing is visible inside a clip without area.
                        None => surface.push_opacity(NormalizedF32::ZERO),
                    }
                    clips += 1;
                }
                DisplayItem::PopClip => {
                    if clips > 0 {
                        surface.pop();
                        clips -= 1;
                    }
                }
                DisplayItem::Glyphs(run) => {
                    let run = page.glyphs.get(run);
                    draw_glyph_run(&mut surface, &run, pdf_fonts.get(run.font)?);
                }
                DisplayItem::Image(image) => {
                    asset_paths.push(image.path.clone());
                    let location = u64::try_from(asset_paths.len())
                        .ok()
                        .and_then(NonZeroU64::new);
                    let form = svg_forms
                        .binary_search_by_key(&image.asset, |(asset, _)| *asset)
                        .ok()
                        .map(|index| &mut svg_forms[index].1);
                    draw_image(&mut surface, image, assets, location, &mut pdf_fonts, form)?;
                }
                DisplayItem::PdfPage(embedded) => {
                    asset_paths.push(embedded.path.clone());
                    let location = u64::try_from(asset_paths.len())
                        .ok()
                        .and_then(NonZeroU64::new);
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
        for _ in 0..clips {
            surface.pop();
        }
        let mut widgets = Vec::new();
        while let Some((_, field)) = fields.next_if(|(index, _)| *index == page_index) {
            cancel.check()?;
            let typesetter = form_typesetter.get_or_insert_with(|| Typesetter::new(text));
            let widget = forms::widget(field, &mut surface, typesetter, &mut pdf_fonts)?;
            widgets.push((widget, field.placement().1));
        }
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
        for (widget, label) in widgets {
            let id = widget.attach(&mut pdf_page, &mut field_tree);
            if tagged {
                form_tags.push((id, label));
            }
        }
        pdf_page.finish();
        Ok(())
    };
    let mut write_result = Ok(());
    let structure = list.paint(text, |index, page| {
        if write_result.is_ok() {
            write_result = write_page(index, page);
        }
    })?;
    write_result?;
    if let Some(structure) = &structure {
        let mut tree = tags::tag_tree(structure, leaves, source.meta.lang.as_deref());
        for (id, label) in form_tags {
            tree.push(krilla::tagging::TagGroup::with_children(
                krilla::tagging::Tag::Form.with_alt_text(Some(label.to_owned())),
                vec![krilla::tagging::Node::Leaf(id)],
            ));
        }
        document.set_tag_tree(tree);
    }
    if !source.form_fields.is_empty() {
        document.set_field_tree(field_tree);
    }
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
    });
    if let Some(svg_glyphs) = &svg_glyphs {
        svg_glyphs.check()?;
    }
    result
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
        surface.push_transform(&Transform::from_row(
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
        Point::from_xy(run.x, run.baseline),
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
    let mut builder = PathBuilder::new();
    builder.push_rect(bounds);
    if let Some(path) = builder.finish() {
        surface.set_fill(Some(pdf_fill(rect.fill)));
        surface.draw_path(&path);
    }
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
    form: Option<&mut Option<krilla::graphic::Graphic>>,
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
    let drawn = match (raster, svg) {
        (Some(image), _) => {
            surface.draw_image(image.pdf.clone(), size);
            Ok(())
        }
        // Scaled from its natural size to `size` and clipped to it.
        (None, Some(svg)) => vector::draw_svg(surface, svg, size, fonts, form),
        (None, None) => Ok(()),
    };
    surface.pop();
    surface.reset_location();
    if clip.is_some() {
        surface.pop();
    }
    drawn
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
    anchors: &HashMap<String, NamedDestination>,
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
