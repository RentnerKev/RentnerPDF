//! Receives the drawing operations of the interpreter.

use super::group::GroupKind;
use super::pixels::PixelRect;
use super::{Canvas, Shape};
use crate::geometry::{BezPath, Rect};
use crate::interpreter::font::GlyphRun;
use crate::interpreter::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, FormGroup, Image, ImageDrawProps, SoftMask,
};

impl<'pdf> Device<'pdf> for Canvas<'_> {
    fn stop_requested(&self) -> bool {
        self.error.is_some() || self.budget.is_cancelled()
    }

    fn accept_text(&mut self, _count: usize) -> bool {
        !self.stop_requested()
    }

    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'pdf>, mode: &DrawMode) {
        if self.ready() {
            let result = self.draw(path, &props, mode);
            self.record(result);
        }
    }

    fn draw_rect(&mut self, rect: &Rect, props: DrawProps<'pdf>, mode: &DrawMode) {
        if !self.ready() || matches!(mode, DrawMode::Invisible) {
            return;
        }
        let result = match mode {
            DrawMode::Fill(_) => self.draw_shape(&Shape::Rect(*rect), &props),
            _ => {
                use crate::geometry::Shape;
                self.draw(&rect.to_path(0.1), &props, mode)
            }
        };
        self.record(result);
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        if self.ready() {
            let result = self.clip(clip_path);
            self.record(result);
        }
    }

    fn push_clip_rect(&mut self, rect: &Rect) {
        if self.ready() {
            let result = self.clip_rect(*rect);
            self.record(result);
        }
    }

    fn pop_clip(&mut self) {
        if self.ready() {
            let result = self.remove_clip();
            self.record(result);
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'pdf>>,
        mode: BlendMode,
    ) {
        self.push_image_group(opacity, mask, mode);
    }

    fn push_image_group(&mut self, opacity: f32, mask: Option<SoftMask<'pdf>>, mode: BlendMode) {
        if self.ready() {
            let bounds = self.drawable_pixels();
            let kind = GroupKind::default();
            let result = self.open_group(opacity, mask.as_ref(), mode, kind, bounds);
            self.record(result);
        }
    }

    fn push_form_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'pdf>>,
        mode: BlendMode,
        group: FormGroup,
    ) {
        if self.ready() {
            let kind = GroupKind {
                isolated: group.isolated,
                knockout: group.knockout,
            };
            let bounds = if group.bbox.is_finite() {
                PixelRect::from_rect(group.bbox, self.size)
            } else {
                PixelRect::full(self.size)
            };
            let result = self.open_group(opacity, mask.as_ref(), mode, kind, bounds);
            self.record(result);
        }
    }

    fn pop_transparency_group(&mut self) {
        if self.ready() {
            let result = self.close_group();
            self.record(result);
        }
    }

    fn draw_glyph_run(
        &mut self,
        run: &GlyphRun<'_, 'pdf>,
        mut props: DrawProps<'pdf>,
        mode: &DrawMode,
    ) {
        if !self.ready() || matches!(mode, DrawMode::Invisible) {
            return;
        }
        if let Some(paint) = self.textures.cell_paint() {
            props.paint = paint;
        }
        let result = self.glyph_run(run, props, mode);
        self.record(result);
    }

    fn draw_image(&mut self, image: Image<'pdf, '_>, props: ImageDrawProps<'pdf>) {
        if self.ready() {
            let result = self.image(&image, &props);
            self.record(result);
        }
    }
}
