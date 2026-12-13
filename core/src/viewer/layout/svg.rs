use crate::assets::SvgImage;
use crate::display::{Fill, Paint, VectorClip, VectorFill, VectorOp, VectorStroke};
use crate::geometry::{Affine, BezPath, Shape};
use crate::interpreter::{BlendMode, ClipPath, FillRule};

use super::{Error, Painter, fill_rule, line_cap, line_join, rectangle, rgba};

enum Scope {
    Transform(Affine),
    Clip,
    Opacity,
}

impl Painter<'_> {
    pub(super) fn svg(
        &mut self,
        image: &SvgImage,
        width: f32,
        height: f32,
        mut transform: Affine,
    ) -> Result<(), Error> {
        if !image.warnings.is_empty() {
            return Err(Error::UnsupportedContent);
        }
        let (sx, sy) = (width / image.width, height / image.height);
        if !sx.is_normal() || !sy.is_normal() {
            return Ok(());
        }
        transform *= Affine::scale_non_uniform(f64::from(sx), f64::from(sy));
        let viewport = rectangle(0.0, 0.0, image.width, image.height);
        if let Some(rect) = super::axis_aligned_transformed_rect(viewport, transform) {
            self.canvas.clip_rect(rect)?;
        } else {
            self.canvas.clip(&ClipPath {
                path: transform * viewport.to_path(0.0),
                fill: FillRule::NonZero,
            })?;
        }
        let mut scopes = Vec::new();
        for op in &image.drawing.ops {
            self.canvas.charge(1)?;
            match op {
                VectorOp::PushTransform(affine) => {
                    scopes.push(Scope::Transform(transform));
                    transform *= Affine::new(affine.0.map(f64::from));
                }
                VectorOp::PushClip(VectorClip::Path(path, rule)) => {
                    self.clip(path, fill_rule(*rule), transform)?;
                    scopes.push(Scope::Clip);
                }
                VectorOp::PushClip(VectorClip::Mask(_)) => return Err(Error::UnsupportedContent),
                VectorOp::PushOpacity(opacity) => {
                    self.canvas
                        .open_group(*opacity, false, BlendMode::Normal, false)?;
                    scopes.push(Scope::Opacity);
                }
                VectorOp::Pop => match scopes.pop().ok_or(Error::InvalidLayout)? {
                    Scope::Transform(previous) => transform = previous,
                    Scope::Clip => self.canvas.remove_clip()?,
                    Scope::Opacity => self.canvas.close_group()?,
                },
                VectorOp::Path(item) => {
                    if let Some(path) = crate::output::vector_path(&item.path) {
                        self.svg_path(&path, item.fill.as_ref(), item.stroke.as_ref(), transform)?;
                    }
                }
                VectorOp::Text(item) => {
                    let path =
                        self.glyphs(&item.font, &item.glyphs, (item.x, item.baseline), item.size)?;
                    self.svg_path(&path, item.fill.as_ref(), item.stroke.as_ref(), transform)?;
                }
                VectorOp::Image(item) => {
                    if item.width > 0.0 && item.height > 0.0 {
                        let offset = Affine::translate((f64::from(item.x), f64::from(item.y)));
                        self.bitmap(&item.image, item.width, item.height, transform * offset)?;
                    }
                }
            }
        }
        if !scopes.is_empty() {
            return Err(Error::InvalidLayout);
        }
        self.canvas.remove_clip()
    }

    fn svg_path(
        &mut self,
        path: &BezPath,
        fill: Option<&VectorFill>,
        stroke: Option<&VectorStroke>,
        transform: Affine,
    ) -> Result<(), Error> {
        if let Some(fill) = fill {
            self.canvas.fill(
                path,
                transform,
                fill_rule(fill.rule),
                paint_color(&fill.paint, fill.opacity)?,
                BlendMode::Normal,
            )?;
        }
        if let Some(stroke) = stroke {
            let (dashes, dash_offset) = match &stroke.dash {
                Some((array, offset)) => (array.as_slice(), *offset),
                None => (&[][..], 0.0),
            };
            self.canvas.stroke_raw(
                path,
                transform,
                stroke.width,
                line_cap(stroke.cap),
                line_join(stroke.join),
                stroke.miter_limit,
                dash_offset,
                dashes,
                paint_color(&stroke.paint, stroke.opacity)?,
                BlendMode::Normal,
            )?;
        }
        Ok(())
    }
}

fn paint_color(paint: &Paint, opacity: f32) -> Result<[u8; 4], Error> {
    match paint {
        Paint::Color([r, g, b]) => Ok(rgba(Fill {
            r: *r,
            g: *g,
            b: *b,
            opacity,
        })),
        Paint::Gradient(_) => Err(Error::UnsupportedContent),
    }
}
