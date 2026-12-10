//! Colour glyphs of the `COLR` table (versions 0 and 1).
//!
//! The glyph is first converted into a list of instructions, because drawing can fail midway
//! (a broken paint graph) and what was already written to the surface cannot be taken back.
//! Only a glyph that converted completely is drawn.

use skrifa::MetadataProvider;
use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode};
use skrifa::instance::Size as FontSize;
use skrifa::outline::DrawSettings;
use skrifa::raw::types::BoundingBox;
use skrifa::{FontRef, OutlineGlyphCollection};

use super::GlyphId;
use super::font::Font;
use super::outline::{OutlineBuilder, OutlinePath};
use crate::blend::BlendMode;
use crate::color::rgb;
use crate::mask::{Mask, MaskType};
use crate::matrix::{Bounds, Matrix};
use crate::num::NormalizedF32;
use crate::paint::{
    Fill, FillRule, LinearGradient, RadialGradient, SpreadMethod, Stop, SweepGradient,
};
use crate::surface::Surface;

/// Whether the font has a colour glyph for the glyph.
pub(crate) fn has_colr_data(font: &Font, glyph: GlyphId) -> bool {
    font.font_ref()
        .is_some_and(|font_ref| font_ref.color_glyphs().get(glyph.to_skrifa()).is_some())
}

/// Draws a `COLR` glyph; `None` if the font has none for the glyph or it is broken.
pub(crate) fn draw_glyph(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
    surface: &mut Surface<'_>,
) -> Option<()> {
    let font_ref = font.font_ref()?;
    let colr_glyphs = font_ref.color_glyphs();
    let colr_glyph = colr_glyphs.get(glyph.to_skrifa())?;

    let mut builder = ColrBuilder::new(font, &font_ref, context_color);
    colr_glyph.paint(font.location_ref(), &mut builder).ok()?;
    let (instructions, bounds) = builder.finish()?;
    let Some(bounds) = bounds.filter(|rect| !is_empty(rect)) else {
        return Some(());
    };
    let bounds = OutlinePath::from_bounds(bounds);

    surface.push_matrix(Matrix::from_scale(1.0, -1.0));
    interpret(instructions, &bounds, surface);
    surface.pop();
    Some(())
}

fn is_empty(bounds: &Bounds) -> bool {
    bounds.left == bounds.right || bounds.top == bounds.bottom
}

/// The box around two boxes. An empty box does not count, and the result must not overflow.
fn join(first: Bounds, second: Bounds) -> Option<Bounds> {
    if is_empty(&second) {
        return Some(first);
    }
    if is_empty(&first) {
        return Some(second);
    }
    let joined = Bounds::from_ltrb(
        first.left.min(second.left),
        first.top.min(second.top),
        first.right.max(second.right),
        first.bottom.max(second.bottom),
    );
    (joined.width().is_finite() && joined.height().is_finite()).then_some(joined)
}

fn interpret(instructions: Vec<Instruction>, bounds: &OutlinePath, surface: &mut Surface<'_>) {
    for instruction in instructions {
        match instruction {
            Instruction::Layer(mode, instructions) => {
                let blend = to_blend_mode(mode).unwrap_or(BlendMode::Normal);
                surface.push_blend_mode(blend);
                surface.push_isolated();
                interpret(instructions, bounds, surface);
                surface.pop();
                surface.pop();
            }
            Instruction::Composite {
                source,
                mode,
                backdrop,
            } => interpret_composite(source, mode, backdrop, bounds, surface),
            Instruction::Filled(fill, mut clips) => {
                let filled = clips.pop().unwrap_or_else(|| bounds.clone());
                let num_clips = clips.len();
                for path in clips {
                    surface.push_clip_path(&path.to_bez_path(), &FillRule::NonZero);
                }

                let old_fill = surface.get_fill().cloned();
                let old_stroke = surface.get_stroke().cloned();
                surface.set_fill(Some(*fill));
                surface.set_stroke(None);
                surface.draw_path(&filled.to_bez_path());
                surface.set_fill(old_fill);
                surface.set_stroke(old_stroke);

                for _ in 0..num_clips {
                    surface.pop();
                }
            }
        }
    }
}

fn interpret_composite(
    source: Vec<Instruction>,
    mode: CompositeMode,
    backdrop: Vec<Instruction>,
    bounds: &OutlinePath,
    surface: &mut Surface<'_>,
) {
    match mode {
        CompositeMode::Clear => {}
        CompositeMode::Src => {
            surface.push_isolated();
            interpret(source, bounds, surface);
            surface.pop();
        }
        CompositeMode::Dest => {
            surface.push_isolated();
            interpret(backdrop, bounds, surface);
            surface.pop();
        }
        CompositeMode::SrcOver => {
            surface.push_isolated();
            interpret(backdrop, bounds, surface);
            interpret(source, bounds, surface);
            surface.pop();
        }
        CompositeMode::DestOver => {
            surface.push_isolated();
            interpret(source, bounds, surface);
            interpret(backdrop, bounds, surface);
            surface.pop();
        }
        CompositeMode::SrcIn => interpret_masked(source, backdrop, bounds, surface),
        CompositeMode::DestIn => interpret_masked(backdrop, source, bounds, surface),
        _ => {
            let Some(blend) = to_blend_mode(mode) else {
                surface.push_isolated();
                interpret(backdrop, bounds, surface);
                interpret(source, bounds, surface);
                surface.pop();
                return;
            };
            surface.push_isolated();
            interpret(backdrop, bounds, surface);
            surface.push_blend_mode(blend);
            surface.push_isolated();
            interpret(source, bounds, surface);
            surface.pop();
            surface.pop();
            surface.pop();
        }
    }
}

fn interpret_masked(
    visible: Vec<Instruction>,
    mask: Vec<Instruction>,
    bounds: &OutlinePath,
    surface: &mut Surface<'_>,
) {
    let mask_stream = {
        let mut builder = surface.stream_builder();
        let mut mask_surface = builder.surface();
        interpret(mask, bounds, &mut mask_surface);
        mask_surface.finish();
        builder.finish()
    };
    surface.push_mask(Mask::new(mask_stream, MaskType::Alpha));
    interpret(visible, bounds, surface);
    surface.pop();
}

/// A bytecode instruction for drawing a colour glyph.
enum Instruction {
    Layer(CompositeMode, Vec<Instruction>),
    Composite {
        source: Vec<Instruction>,
        mode: CompositeMode,
        backdrop: Vec<Instruction>,
    },
    Filled(Box<Fill>, Vec<OutlinePath>),
}

fn to_blend_mode(mode: CompositeMode) -> Option<BlendMode> {
    match mode {
        CompositeMode::SrcOver => Some(BlendMode::Normal),
        CompositeMode::Screen => Some(BlendMode::Screen),
        CompositeMode::Overlay => Some(BlendMode::Overlay),
        CompositeMode::Darken => Some(BlendMode::Darken),
        CompositeMode::Lighten => Some(BlendMode::Lighten),
        CompositeMode::ColorDodge => Some(BlendMode::ColorDodge),
        CompositeMode::ColorBurn => Some(BlendMode::ColorBurn),
        CompositeMode::HardLight => Some(BlendMode::HardLight),
        CompositeMode::SoftLight => Some(BlendMode::SoftLight),
        CompositeMode::Difference => Some(BlendMode::Difference),
        CompositeMode::Exclusion => Some(BlendMode::Exclusion),
        CompositeMode::Multiply => Some(BlendMode::Multiply),
        CompositeMode::HslHue => Some(BlendMode::Hue),
        CompositeMode::HslColor => Some(BlendMode::Color),
        CompositeMode::HslLuminosity => Some(BlendMode::Luminosity),
        CompositeMode::HslSaturation => Some(BlendMode::Saturation),
        _ => None,
    }
}

fn to_spread_method(extend: skrifa::color::Extend) -> SpreadMethod {
    match extend {
        skrifa::color::Extend::Repeat => SpreadMethod::Repeat,
        skrifa::color::Extend::Reflect => SpreadMethod::Reflect,
        skrifa::color::Extend::Pad | skrifa::color::Extend::Unknown => SpreadMethod::Pad,
    }
}

/// Converts the paint graph of a glyph into instructions.
struct ColrBuilder<'a> {
    font: &'a Font,
    font_ref: &'a FontRef<'a>,
    outline_glyphs: OutlineGlyphCollection<'a>,
    context_color: rgb::Color,
    clips: Vec<Vec<OutlinePath>>,
    stack: Vec<(Vec<Instruction>, bool)>,
    bounds: Option<Bounds>,
    layers: Vec<CompositeMode>,
    transforms: Vec<Matrix>,
    error: bool,
}

impl<'a> ColrBuilder<'a> {
    fn new(font: &'a Font, font_ref: &'a FontRef<'a>, context_color: rgb::Color) -> Self {
        Self {
            font,
            font_ref,
            outline_glyphs: font_ref.outline_glyphs(),
            context_color,
            stack: vec![(vec![], true)],
            bounds: None,
            transforms: vec![Matrix::IDENTITY],
            clips: vec![vec![]],
            layers: vec![],
            error: false,
        }
    }

    fn finish(mut self) -> Option<(Vec<Instruction>, Option<Bounds>)> {
        if self.error {
            return None;
        }
        let (instructions, bounded) = self.stack.pop()?;
        // A colour glyph needs to be bounded to be valid.
        bounded.then_some((instructions, self.bounds))
    }

    fn push_clip(&mut self, path: OutlinePath) {
        let Some(mut clips) = self.clips.last().cloned() else {
            self.error = true;
            return;
        };
        let Some(path_bounds) = path.bounds() else {
            self.error = true;
            return;
        };
        self.bounds = match self.bounds {
            Some(bounds) => join(bounds, path_bounds),
            None => Some(path_bounds),
        };
        if self.bounds.is_none() {
            self.error = true;
            return;
        }
        clips.push(path);
        self.clips.push(clips);
    }

    fn palette_index_to_color(
        &self,
        palette_index: u16,
        alpha: f32,
    ) -> Option<(rgb::Color, NormalizedF32)> {
        let alpha = alpha.clamp(0.0, 1.0);
        if palette_index != u16::MAX {
            let palettes = self.font_ref.color_palettes();
            let palette = palettes.get(0)?;
            let color = palette.colors().get(usize::from(palette_index))?;
            Some((
                rgb::Color::new(color.red, color.green, color.blue),
                NormalizedF32::new(alpha * f32::from(color.alpha) / 255.0)?,
            ))
        } else {
            Some((self.context_color, NormalizedF32::new(alpha)?))
        }
    }

    fn stops(&self, stops: &[ColorStop]) -> Option<Vec<Stop>> {
        let mut converted = vec![];
        for stop in stops {
            let (color, alpha) = self.palette_index_to_color(stop.palette_index, stop.alpha)?;
            converted.push(Stop {
                offset: NormalizedF32::new(stop.offset)?,
                color: color.into(),
                opacity: alpha,
            });
        }
        Some(converted)
    }

    fn fill_for(&self, brush: Brush<'_>) -> Option<Fill> {
        let transform = self.transforms.last().copied();
        Some(match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => {
                let (color, alpha) = self.palette_index_to_color(palette_index, alpha)?;
                Fill {
                    paint: color.into(),
                    opacity: alpha,
                    rule: Default::default(),
                }
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => {
                let stops = self.stops(color_stops)?;
                let linear = LinearGradient {
                    x1: p0.x,
                    y1: p0.y,
                    x2: p1.x,
                    y2: p1.y,
                    stops,
                    spread_method: to_spread_method(extend),
                    transform: transform?.to_affine(),
                    anti_alias: false,
                };
                Fill {
                    paint: linear.into(),
                    opacity: NormalizedF32::ONE,
                    rule: Default::default(),
                }
            }
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => {
                let stops = self.stops(color_stops)?;
                let radial = RadialGradient {
                    fx: c0.x,
                    fy: c0.y,
                    fr: r0,
                    cx: c1.x,
                    cy: c1.y,
                    cr: r1,
                    stops,
                    spread_method: to_spread_method(extend),
                    transform: transform?.to_affine(),
                    anti_alias: false,
                };
                Fill {
                    paint: radial.into(),
                    opacity: NormalizedF32::ONE,
                    rule: Default::default(),
                }
            }
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => {
                let stops = self.stops(color_stops)?;
                // Sweep gradients of the output go the other way round than those of COLR,
                // so the y axis is flipped.
                let transform = transform?.pre_concat(Matrix::from_scale(1.0, -1.0));
                let sweep = SweepGradient {
                    cx: c0.x,
                    cy: -c0.y,
                    start_angle,
                    end_angle,
                    stops,
                    spread_method: to_spread_method(extend),
                    transform: transform.to_affine(),
                    anti_alias: false,
                };
                Fill {
                    paint: sweep.into(),
                    opacity: NormalizedF32::ONE,
                    rule: Default::default(),
                }
            }
        })
    }
}

impl ColorPainter for ColrBuilder<'_> {
    fn push_transform(&mut self, transform: skrifa::color::Transform) {
        let Some(last) = self.transforms.last() else {
            self.error = true;
            return;
        };
        let new = last.pre_concat(Matrix::from_row(
            transform.xx,
            transform.yx,
            transform.xy,
            transform.yy,
            transform.dx,
            transform.dy,
        ));
        self.transforms.push(new);
    }

    fn pop_transform(&mut self) {
        if self.transforms.pop().is_none() {
            self.error = true;
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: skrifa::GlyphId) {
        let mut builder = OutlineBuilder::new();
        let Some(outline) = self.outline_glyphs.get(glyph_id) else {
            self.error = true;
            return;
        };
        let drawn = outline.draw(
            DrawSettings::unhinted(FontSize::unscaled(), self.font.location_ref()),
            &mut builder,
        );
        if drawn.is_err() {
            self.error = true;
            return;
        }
        let Some(path) = builder
            .finish()
            .and_then(|path| path.transform(*self.transforms.last()?))
        else {
            self.error = true;
            return;
        };
        self.push_clip(path);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        use skrifa::outline::OutlinePen;
        let mut builder = OutlineBuilder::new();
        builder.move_to(clip_box.x_min, clip_box.y_min);
        builder.line_to(clip_box.x_min, clip_box.y_max);
        builder.line_to(clip_box.x_max, clip_box.y_max);
        builder.line_to(clip_box.x_max, clip_box.y_min);
        builder.close();
        let Some(path) = builder
            .finish()
            .and_then(|path| path.transform(*self.transforms.last()?))
        else {
            self.error = true;
            return;
        };
        self.push_clip(path);
    }

    fn pop_clip(&mut self) {
        if self.clips.pop().is_none() {
            self.error = true;
        }
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let Some(fill) = self.fill_for(brush) else {
            self.error = true;
            return;
        };
        // The proper implementation would apply all clip paths and then paint the whole
        // visible area. That produces artifacts in Chrome when zooming. The last clip path
        // is filled instead, and the others clip it.
        let Some(clips) = self.clips.last().cloned() else {
            self.error = true;
            return;
        };
        let Some((stack, bounded)) = self.stack.last_mut() else {
            self.error = true;
            return;
        };
        *bounded &= !clips.is_empty();
        stack.push(Instruction::Filled(Box::new(fill), clips));
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        self.layers.push(composite_mode);
        self.stack.push((vec![], true));
    }

    fn pop_layer(&mut self) {
        let (Some(composite), Some((mut instructions, bounded))) =
            (self.layers.pop(), self.stack.pop())
        else {
            self.error = true;
            return;
        };
        let Some((stack, parent_bounded)) = self.stack.last_mut() else {
            self.error = true;
            return;
        };
        // How skrifa handles composite operations: everything is wrapped in a `SrcOver`
        // base layer.
        *parent_bounded = match composite {
            CompositeMode::Clear => true,
            CompositeMode::Src | CompositeMode::SrcOut => bounded,
            CompositeMode::Dest | CompositeMode::DestOut => *parent_bounded,
            CompositeMode::SrcIn | CompositeMode::DestIn => bounded || *parent_bounded,
            _ => bounded && *parent_bounded,
        };
        if composite == CompositeMode::SrcOver
            && matches!(instructions.last(), Some(Instruction::Layer(..)))
            && let Some(Instruction::Layer(mode, source)) = instructions.pop()
        {
            stack.push(Instruction::Composite {
                source,
                mode,
                backdrop: instructions,
            });
            return;
        }
        stack.push(Instruction::Layer(composite, instructions));
    }
}
