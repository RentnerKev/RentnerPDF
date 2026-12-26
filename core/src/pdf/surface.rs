//! Surfaces: the drawing API.
//!
//! A surface has its origin in the top-left corner and the y axis pointing down. Fill and
//! stroke are set once and used by every following `draw_*` call. `push_*` methods change the
//! transform, clip, opacity, blend mode or mask of everything drawn until the matching
//! [`Surface::pop`]; a surface that is dropped with pushes left open pops them.
//!
//! Layers (`push_opacity`, `push_mask`, `push_isolated`) draw into their own content builder
//! and are placed as a form XObject when they are popped.
//!
//! `draw_glyphs` shows glyph runs; see the `text` module for how fonts are embedded.
//!
//! `start_tagged` and `end_tagged` mark the content of a tagged page for the tag tree. The
//! marked content of a layer gets its own ids, because the layer becomes a form XObject.

use std::num::NonZeroU64;

use crate::geometry::matrix::{Bounds, Matrix};
use crate::geometry::{Affine, BezPath, Point, Rect, Size};
use crate::pdf::blend::BlendMode;
use crate::pdf::color::rgb;
use crate::pdf::configure::{ValidationError, VersionedFeature};
use crate::pdf::content::ContentBuilder;
use crate::pdf::embedded_pdf::PdfDocument;
use crate::pdf::graphic::Graphic;
use crate::pdf::graphics_state::ExtGState;
use crate::pdf::image::Image;
use crate::pdf::mask::Mask;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{Fill, FillRule, Paint, Stroke};
use crate::pdf::serialize::{Cacheable, Serializer};
use crate::pdf::stream::{Stream, StreamBuilder};
use crate::pdf::tagging::{ArtifactType, ContentTag, Identifier, IdentifierType};
use crate::pdf::text::{Font, Glyph, draw_glyph};
use crate::pdf::writer::Name;
use crate::shadow::BlurredBox;

/// Associates drawing operations with an identifier chosen by the caller, so that a
/// validation error can be traced back to what caused it.
pub type Location = NonZeroU64;

enum PushInstruction {
    Transform,
    Opacity(NormalizedF32),
    ClipPath,
    BlendMode,
    Mask(Box<Mask>),
    Isolated,
}

/// The content builders being written: the root and the layers pushed on it.
struct Builders {
    root: ContentBuilder,
    layers: Vec<ContentBuilder>,
    /// The transform of the root relative to the outermost surface.
    root_base: Matrix,
    /// The transforms of the layers relative to the outermost surface.
    layer_bases: Vec<Matrix>,
}

impl Builders {
    fn has_active_marked_content(&self) -> bool {
        self.root.active_marked_content || self.layers.iter().any(|l| l.active_marked_content)
    }

    fn current(&self) -> &ContentBuilder {
        self.layers.last().unwrap_or(&self.root)
    }

    fn current_mut(&mut self) -> &mut ContentBuilder {
        self.layers.last_mut().unwrap_or(&mut self.root)
    }

    /// Starts a layer whose content is drawn with the current transform.
    fn push(&mut self, builder: ContentBuilder) {
        self.layer_bases.push(self.ctm());
        self.layers.push(builder);
    }

    fn pop(&mut self) -> Option<ContentBuilder> {
        self.layer_bases.pop();
        self.layers.pop()
    }

    fn ctm(&self) -> Matrix {
        self.layer_bases
            .last()
            .unwrap_or(&self.root_base)
            .pre_concat(self.current().cur_transform())
    }
}

/// A drawing area with its origin in the top-left corner and the y axis pointing down.
///
/// Fill and stroke apply to every following `draw_*` call. Each `push_*` call lasts until
/// the matching [`Surface::pop`]; pushes left open are popped when the surface is dropped.
pub struct Surface<'a> {
    ser: &'a mut Serializer,
    fill: Option<Fill>,
    stroke: Option<Stroke>,
    builders: Builders,
    push_instructions: Vec<PushInstruction>,
    /// The index of the page if the surface draws on a page that is tagged.
    tagging: Option<usize>,
    finish: Box<dyn FnMut(Stream, u32) + 'a>,
}

impl<'a> Surface<'a> {
    pub(crate) fn new(
        ser: &'a mut Serializer,
        root: ContentBuilder,
        base_transform: Matrix,
        tagging: Option<usize>,
        finish: Box<dyn FnMut(Stream, u32) + 'a>,
    ) -> Self {
        Self {
            ser,
            fill: None,
            stroke: None,
            builders: Builders {
                root,
                layers: Vec::new(),
                root_base: base_transform,
                layer_bases: Vec::new(),
            },
            push_instructions: Vec::new(),
            tagging,
            finish,
        }
    }

    /// Associates the following operations with `location`.
    pub fn set_location(&mut self, location: Location) {
        self.ser.location = Some(location);
    }

    /// Removes the location.
    pub fn reset_location(&mut self) {
        self.ser.location = None;
    }

    /// A builder for a stream that is independent of this surface, for masks, patterns and
    /// graphics. The transform of the surface is the base of the stream's surface.
    pub fn stream_builder(&mut self) -> StreamBuilder<'_> {
        let base = self.builders.ctm();
        StreamBuilder::new(self.ser, base)
    }

    /// The current transformation matrix of the surface, relative to where the outermost
    /// surface began.
    pub fn ctm(&self) -> Affine {
        self.builders.ctm().to_affine()
    }

    /// Sets the fill of the following drawing operations; `None` disables filling. If neither
    /// fill nor stroke is set, shapes are filled black.
    pub fn set_fill(&mut self, fill: Option<Fill>) {
        self.fill = fill;
    }

    /// The fill.
    pub fn get_fill(&self) -> Option<&Fill> {
        self.fill.as_ref()
    }

    /// Sets the stroke of the following drawing operations; `None` disables stroking.
    pub fn set_stroke(&mut self, stroke: Option<Stroke>) {
        self.stroke = stroke;
    }

    /// The stroke.
    pub fn get_stroke(&self) -> Option<&Stroke> {
        self.stroke.as_ref()
    }

    /// The fill and stroke to draw with, split in two draws where viewers disagree on how
    /// to combine them (see `has_complex_fill_or_stroke`).
    fn draw_with(
        &mut self,
        mut draw: impl FnMut(&mut ContentBuilder, &mut Serializer, Option<&Fill>, Option<&Stroke>),
    ) {
        let (fill, stroke) = (self.fill.take(), self.stroke.take());
        let default = Fill::default();
        let complex = Self::has_complex_fill_or_stroke(fill.as_ref(), stroke.as_ref());
        let builder = self.builders.current_mut();
        if fill.is_some() || stroke.is_some() {
            if complex {
                draw(builder, self.ser, fill.as_ref(), None);
                draw(builder, self.ser, None, stroke.as_ref());
            } else {
                draw(builder, self.ser, fill.as_ref(), stroke.as_ref());
            }
        } else {
            draw(builder, self.ser, Some(&default), None);
        }
        self.fill = fill;
        self.stroke = stroke;
    }

    /// Draws a path with the current fill and stroke.
    pub fn draw_path(&mut self, path: &BezPath) {
        self.draw_with(|builder, ser, fill, stroke| builder.draw_path(path, fill, stroke, ser));
    }

    /// Draws an axis-aligned rectangle with the current fill and stroke.
    pub fn draw_rect(&mut self, rect: Rect) {
        let Some(bounds) = Bounds::from_rect(rect) else {
            return;
        };
        self.draw_with(|builder, ser, fill, stroke| builder.draw_rect(bounds, fill, stroke, ser));
    }

    /// Concatenates a transform to the current transformation matrix.
    pub fn push_transform(&mut self, transform: &Affine) {
        self.push_matrix(Matrix::from_affine(*transform));
    }

    pub(crate) fn push_matrix(&mut self, transform: Matrix) {
        self.push_instructions.push(PushInstruction::Transform);
        let builder = self.builders.current_mut();
        builder.save_graphics_state();
        builder.concat_transform(transform);
    }

    /// Sets a blend mode for what is drawn until the matching `pop`.
    pub fn push_blend_mode(&mut self, blend_mode: BlendMode) {
        self.push_instructions.push(PushInstruction::BlendMode);
        let builder = self.builders.current_mut();
        builder.save_graphics_state();
        builder.set_blend_mode(blend_mode);
    }

    /// Clips what is drawn until the matching `pop` to the inside of a path.
    pub fn push_clip_path(&mut self, path: &BezPath, clip_rule: &FillRule) {
        self.push_instructions.push(PushInstruction::ClipPath);
        self.builders.current_mut().push_clip_path(path, *clip_rule);
    }

    /// Masks what is drawn until the matching `pop`.
    pub fn push_mask(&mut self, mask: Mask) {
        self.push_instructions
            .push(PushInstruction::Mask(Box::new(mask)));
        self.push_layer();
    }

    /// Multiplies the opacity of everything drawn until the matching `pop`. Opacities stack:
    /// two pushes of 0.5 give 0.25.
    pub fn push_opacity(&mut self, opacity: NormalizedF32) {
        self.push_instructions
            .push(PushInstruction::Opacity(opacity));
        if opacity != NormalizedF32::ONE {
            self.push_layer();
        }
    }

    /// Draws everything until the matching `pop` as an isolated transparency group.
    pub fn push_isolated(&mut self) {
        self.push_instructions.push(PushInstruction::Isolated);
        self.push_layer();
    }

    fn push_layer(&mut self) {
        let mut builder = ContentBuilder::new(Matrix::IDENTITY, true, self.ser);
        // The content of the layer ends up in its own form XObject, whose marked-content
        // sequences have their own ids and entry of the parent tree (ISO 32000-2, 14.7.5.4).
        builder.xobject_tag = self.tagging.map(|_| self.ser.new_xobject_tag());
        self.builders.push(builder);
    }

    fn pop_layer(&mut self) -> Option<Stream> {
        let builder = self.builders.pop()?;
        Some(builder.finish(self.ser))
    }

    /// Ends the most recent `push_*`. Does nothing if there is none.
    pub fn pop(&mut self) {
        let Some(instruction) = self.push_instructions.pop() else {
            return;
        };
        match instruction {
            PushInstruction::Transform | PushInstruction::BlendMode => {
                self.builders.current_mut().restore_graphics_state();
            }
            PushInstruction::ClipPath => self.builders.current_mut().pop_clip_path(),
            PushInstruction::Opacity(opacity) => {
                if opacity != NormalizedF32::ONE
                    && let Some(stream) = self.pop_layer()
                {
                    self.builders
                        .current_mut()
                        .draw_opacified(self.ser, opacity, stream);
                }
            }
            PushInstruction::Mask(mask) => {
                if let Some(stream) = self.pop_layer() {
                    self.builders
                        .current_mut()
                        .draw_masked(self.ser, *mask, stream);
                }
            }
            PushInstruction::Isolated => {
                if let Some(stream) = self.pop_layer() {
                    self.builders.current_mut().draw_isolated(self.ser, stream);
                }
            }
        }
    }

    /// Draws a bitmap image scaled to `size`, with its top-left corner at the origin.
    pub fn draw_image(&mut self, image: Image, size: Size) {
        self.builders
            .current_mut()
            .draw_image(self.ser, image, size);
    }

    /// Draws a graphic. Drawing it again costs little space.
    pub fn draw_graphic(&mut self, graphic: Graphic) {
        self.builders
            .current_mut()
            .draw_xobject(self.ser, graphic.x_object, &ExtGState::new());
    }

    /// Draws a page of another PDF scaled to `size`, with its top-left corner at the origin.
    pub fn draw_pdf_page(&mut self, pdf: &PdfDocument, size: Size, page_index: usize) {
        let fresh = self.ser.new_ref();
        let object = self
            .ser
            .embedded
            .add_xobject(pdf, page_index, fresh, self.ser.location);
        // An invalid page index is reported when the document is finished; dummy
        // dimensions do for now.
        let (width, height) = pdf
            .pages()
            .get(page_index)
            .map_or((1.0, 1.0), |page| page.render_dimensions());
        let scale = Matrix::from_scale(size.width as f32 / width, size.height as f32 / height);
        self.push_matrix(scale);
        // The surface flipped the y axis, and the embedded page is y-up as well.
        self.push_matrix(Matrix::from_row(1.0, 0.0, 0.0, -1.0, 0.0, height));
        let bbox = Bounds::from_ltrb(0.0, 0.0, width, height);
        self.builders
            .current_mut()
            .draw_xobject_by_reference(self.ser, bbox, object);
        self.pop();
        self.pop();
    }

    pub(crate) fn draw_shading(&mut self, shading: &(impl Cacheable + Clone)) {
        self.builders.current_mut().draw_shading(self.ser, shading);
    }

    /// Fills a path where a blurred box is, or where it is not, as strong as the blur.
    pub(crate) fn draw_blurred(
        &mut self,
        path: &BezPath,
        fill: &Fill,
        shape: BlurredBox,
        inverse: bool,
    ) {
        let builder = self.builders.current_mut();
        builder.draw_blurred(self.ser, path, fill, shape, inverse);
    }

    pub(crate) fn draw_opacified_stream(&mut self, opacity: NormalizedF32, stream: Stream) {
        self.builders
            .current_mut()
            .draw_opacified(self.ser, opacity, stream);
    }

    /// The settings function that draws SVG glyphs.
    pub(crate) fn render_svg_glyph_fn(&self) -> crate::pdf::serialize::RenderSvgGlyphFn {
        self.ser.settings.render_svg_glyph_fn
    }

    fn context_color(&self) -> rgb::Color {
        self.fill
            .as_ref()
            .and_then(|fill| fill.paint.as_rgb())
            .or_else(|| {
                self.stroke
                    .as_ref()
                    .and_then(|stroke| stroke.paint.as_rgb())
            })
            .unwrap_or_default()
    }

    /// Draws the glyphs as paths (or as colour glyphs) with the current fill and stroke.
    fn outline_glyphs(
        &mut self,
        glyphs: &[impl Glyph],
        context_color: rgb::Color,
        start: Point,
        font: &Font,
        font_size: f32,
    ) {
        let (mut cur_x, mut cur_y) = (start.x as f32, start.y as f32);
        let scale = font_size / font.units_per_em();
        for glyph in glyphs {
            let base = Matrix::from_translate(
                cur_x + glyph.x_offset(font_size),
                cur_y - glyph.y_offset(font_size),
            )
            .pre_concat(Matrix::from_scale(scale, -scale));
            draw_glyph(font, context_color, glyph.glyph_id(), base, self);
            cur_x += glyph.x_advance(font_size);
            cur_y -= glyph.y_advance(font_size);
        }
    }

    /// Draws a run of glyphs with the current fill and stroke. The glyphs are placed from
    /// `start` along the baseline; `text` is the text that their ranges point into.
    ///
    /// With `outlined`, the glyphs are drawn as paths and cannot be selected or searched.
    /// Otherwise they are text: CID fonts for outlines, Type 3 fonts for colour glyphs.
    pub fn draw_glyphs(
        &mut self,
        start: Point,
        glyphs: &[impl Glyph],
        font: Font,
        text: &str,
        font_size: f32,
        outlined: bool,
    ) {
        let context_color = self.context_color();
        if outlined {
            self.outline_glyphs(glyphs, context_color, start, &font, font_size);
            return;
        }
        let origin = (start.x as f32, start.y as f32);
        let (fill, stroke) = (self.fill.take(), self.stroke.take());
        let default = Fill::default();
        let complex = Self::has_complex_fill_or_stroke(fill.as_ref(), stroke.as_ref());
        let builder = self.builders.current_mut();
        match (fill.as_ref(), stroke.as_ref()) {
            (Some(_), Some(_)) if complex => {
                // Fill and stroke are drawn separately: the text is filled as text and the
                // glyphs are then drawn as paths with the current fill and stroke.
                builder.draw_glyphs(
                    origin,
                    self.ser,
                    fill.as_ref(),
                    None,
                    context_color,
                    glyphs,
                    &font,
                    text,
                    font_size,
                );
                self.fill = fill.clone();
                self.stroke = stroke.clone();
                self.outline_glyphs(glyphs, context_color, start, &font, font_size);
            }
            (None, None) => builder.draw_glyphs(
                origin,
                self.ser,
                Some(&default),
                None,
                context_color,
                glyphs,
                &font,
                text,
                font_size,
            ),
            (fill, stroke) => builder.draw_glyphs(
                origin,
                self.ser,
                fill,
                stroke,
                context_color,
                glyphs,
                &font,
                text,
                font_size,
            ),
        }
        self.fill = fill;
        self.stroke = stroke;
    }

    /// Starts content that belongs to the tag tree: a span of text, other content or an
    /// artifact. Returns the identifier to place in the [`TagTree`](crate::pdf::tagging::TagTree);
    /// artifacts have none that matters. Marked content cannot be nested, not even across
    /// layers; starting it again before [`Surface::end_tagged`] fails the document.
    ///
    /// Does nothing on a page of a document without tagging.
    pub fn start_tagged(&mut self, tag: ContentTag<'_>) -> Identifier {
        let Some(page_index) = self.tagging else {
            return Identifier::dummy();
        };
        if self.builders.has_active_marked_content() {
            self.ser.report_misuse("marked content cannot be nested");
            return Identifier::dummy();
        }
        let version = self.ser.settings.pdf_version();
        match tag {
            // An artifact is not part of the structure and has no id, so a placeholder
            // identifier stands in for it.
            ContentTag::Artifact(artifact) => {
                if matches!(artifact.kind, ArtifactType::Header | ArtifactType::Footer)
                    && version
                        < VersionedFeature::HeaderFooterArtifactSubtypes.minimum_pdf_version()
                {
                    let location = self.ser.location;
                    self.ser
                        .register_validation_error(ValidationError::RequiresNewerPdfVersion(
                            VersionedFeature::HeaderFooterArtifactSubtypes,
                            location,
                        ));
                }
                let builder = self.builders.current_mut();
                if artifact.requires_properties(version) {
                    builder.start_marked_content_with_properties(version, None, &tag);
                } else {
                    builder.start_marked_content(tag.name());
                }
                if artifact.requires_bbox(version) && artifact.bbox.is_none() {
                    self.ser
                        .report_misuse("a background artifact needs a bounding box in PDF 1.7");
                }
                Identifier::dummy()
            }
            ContentTag::Span(_) | ContentTag::Other => {
                let builder = self.builders.current_mut();
                let mcid = builder.alloc_mcid();
                let identifier = match builder.xobject_tag {
                    Some(tag) => IdentifierType::XObject {
                        page_index,
                        tag,
                        mcid,
                    },
                    None => IdentifierType::Page { page_index, mcid },
                };
                builder.start_marked_content_with_properties(version, Some(mcid), &tag);
                Identifier::new(identifier)
            }
        }
    }

    /// Ends the content that [`Surface::start_tagged`] started.
    pub fn end_tagged(&mut self) {
        if self.tagging.is_some() {
            self.builders.current_mut().end_marked_content();
        }
    }

    /// Starts the text of a form field: it is drawn with device colours, and viewers can
    /// replace it with their own rendering. Ended by [`Surface::end_variable_text`].
    pub fn start_variable_text(&mut self) {
        let builder = self.builders.current_mut();
        builder.active_variable_text = true;
        builder.start_marked_content(Name(b"Tx"));
    }

    /// Ends the text of a form field.
    pub fn end_variable_text(&mut self) {
        let builder = self.builders.current_mut();
        builder.end_marked_content();
        builder.active_variable_text = false;
    }

    /// Finishes the surface; the same as dropping it.
    pub fn finish(self) {}

    /// Viewers combine some fills and strokes inconsistently: a stroke with an opacity, and
    /// a gradient whose stops have opacities (which needs a soft mask that would cover the
    /// fill and the stroke). These are drawn as two operations.
    fn has_complex_fill_or_stroke(fill: Option<&Fill>, stroke: Option<&Stroke>) -> bool {
        let complex_stroke = stroke.is_some_and(|stroke| {
            stroke.opacity != NormalizedF32::ONE || Paint::has_stop_opacity(&stroke.paint)
        });
        let complex_fill = fill.is_some_and(|fill| Paint::has_stop_opacity(&fill.paint));
        complex_fill || complex_stroke
    }
}

impl Drop for Surface<'_> {
    fn drop(&mut self) {
        while !self.push_instructions.is_empty() {
            self.pop();
        }
        let placeholder = ContentBuilder::new(Matrix::IDENTITY, false, self.ser);
        let root = std::mem::replace(&mut self.builders.root, placeholder);
        let mcids = root.mcids;
        let stream = root.finish(self.ser);
        (self.finish)(stream, mcids);
    }
}
