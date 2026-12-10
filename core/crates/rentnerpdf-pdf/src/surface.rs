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
//! EXTENSION (stage 6): `start_tagged`/`end_tagged` use the same accessor to start and end
//! marked content, and allocate their ids from the builder (`alloc_mcid`).

use std::num::NonZeroU64;

use crate::blend::BlendMode;
use crate::color::rgb;
use crate::content::ContentBuilder;
use crate::embed::PdfDocument;
use crate::geometry::{Affine, BezPath, Point, Rect, Size};
use crate::graphic::Graphic;
use crate::graphics_state::ExtGState;
use crate::image::Image;
use crate::mask::Mask;
use crate::matrix::{Bounds, Matrix};
use crate::num::NormalizedF32;
use crate::paint::{Fill, FillRule, Paint, Stroke};
use crate::serialize::Serializer;
use crate::shading::ShadingFunction;
use crate::stream::{Stream, StreamBuilder};
use crate::text::{Font, Glyph, draw_glyph};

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
    finish: Box<dyn FnMut(Stream, u32) + 'a>,
}

impl<'a> Surface<'a> {
    pub(crate) fn new(
        ser: &'a mut Serializer,
        root: ContentBuilder,
        base_transform: Matrix,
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
            finish,
        }
    }

    /// The content builder that drawing currently goes to.
    #[allow(dead_code)]
    pub(crate) fn builder_mut(&mut self) -> (&mut ContentBuilder, &mut Serializer) {
        (self.builders.current_mut(), self.ser)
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
        let builder = ContentBuilder::new(Matrix::IDENTITY, true, self.ser);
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

    pub(crate) fn draw_shading(&mut self, shading: &ShadingFunction) {
        self.builders.current_mut().draw_shading(self.ser, shading);
    }

    pub(crate) fn draw_opacified_stream(&mut self, opacity: NormalizedF32, stream: Stream) {
        self.builders
            .current_mut()
            .draw_opacified(self.ser, opacity, stream);
    }

    /// The settings function that draws SVG glyphs.
    pub(crate) fn render_svg_glyph_fn(&self) -> crate::serialize::RenderSvgGlyphFn {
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
