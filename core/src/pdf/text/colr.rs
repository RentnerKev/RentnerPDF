//! Colour glyphs of the `COLR` table (versions 0 and 1).
//!
//! The glyph is first converted into a list of instructions, because drawing can fail midway
//! (a broken paint graph) and what was already written to the surface cannot be taken back.
//! Only a glyph that converted completely is drawn.

mod gradient;
mod paint;
mod tables;
#[cfg(test)]
mod tests;

use super::GlyphId;
use super::font::Font;
use super::outline::{GlyphOutlines, OutlineBuilder, OutlinePath};
use crate::fonts::pen::OutlinePen;
use crate::fonts::sfnt::FontRef;
use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::blend::BlendMode;
use crate::pdf::color::rgb;
use crate::pdf::mask::{Mask, MaskType};
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{
    Fill, FillRule, LinearGradient, RadialGradient, SpreadMethod, Stop, SweepGradient,
};
use crate::pdf::surface::Surface;

pub(crate) use paint::CompositeMode;
use paint::{Brush, ColorStop, Extend};
use tables::{Colr, Palette};

pub(super) fn has_colr_table(font: &FontRef<'_>) -> bool {
    Colr::new(font).is_some()
}

/// Whether the font has a colour glyph for the glyph.
pub(crate) fn has_colr_data(font: &Font, glyph: GlyphId) -> bool {
    font.tables()
        .and_then(|tables| Colr::new(&tables)?.root(glyph))
        .is_some()
}

/// A converted `COLR` glyph in font units, y up.
pub(crate) struct ColorLayers {
    pub(crate) instructions: Vec<Instruction>,
    /// The box around the glyph, which fills without a path cover.
    pub(crate) bounds: OutlinePath,
}

/// Draws a `COLR` glyph; `None` if the font has none for the glyph or it is broken.
pub(crate) fn draw_glyph(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
    surface: &mut Surface<'_>,
) -> Option<()> {
    if let Some(layers) = layers(font, context_color, glyph)? {
        surface.push_matrix(Matrix::from_scale(1.0, -1.0));
        interpret(layers.instructions, &layers.bounds, surface);
        surface.pop();
    }
    Some(())
}

/// Converts a `COLR` glyph: `None` if the font has none for the glyph or it is broken,
/// `Some(None)` for a blank one.
pub(crate) fn layers(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
) -> Option<Option<ColorLayers>> {
    let tables = font.tables()?;
    let colr = Colr::new(&tables)?;
    let root = colr.root(glyph)?;
    let mut builder = ColrBuilder::new(
        GlyphOutlines::new(font)?,
        Palette::new(&tables),
        context_color,
    );
    paint::paint(
        colr,
        root,
        glyph,
        font.location().effective_coords(),
        &mut builder,
    )?;
    let (instructions, bounds) = builder.finish()?;
    Some(
        bounds
            .filter(|rect| !is_empty(rect))
            .map(|bounds| ColorLayers {
                instructions,
                bounds: OutlinePath::from_bounds(bounds),
            }),
    )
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
                surface.push_blend_mode(mode.layer_blend());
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
    match Composition::of(source, mode, backdrop) {
        Composition::Group(parts) => {
            if !parts.is_empty() {
                surface.push_isolated();
                for part in parts {
                    interpret(part, bounds, surface);
                }
                surface.pop();
            }
        }
        Composition::Masked { visible, mask } => interpret_masked(visible, mask, bounds, surface),
        Composition::Blended {
            backdrop,
            blend,
            source,
        } => {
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

/// How two parts of a glyph are combined with the operations that PDF has.
pub(crate) enum Composition {
    /// The parts, painted over each other in an isolated group.
    Group(Vec<Vec<Instruction>>),
    /// What is visible, inside of what the mask covers.
    Masked {
        visible: Vec<Instruction>,
        mask: Vec<Instruction>,
    },
    /// The source, blended with the backdrop in an isolated group.
    Blended {
        backdrop: Vec<Instruction>,
        blend: BlendMode,
        source: Vec<Instruction>,
    },
}

impl Composition {
    pub(crate) fn of(
        source: Vec<Instruction>,
        mode: CompositeMode,
        backdrop: Vec<Instruction>,
    ) -> Self {
        match mode {
            CompositeMode::Clear => Self::Group(Vec::new()),
            CompositeMode::Src => Self::Group(vec![source]),
            CompositeMode::Dest => Self::Group(vec![backdrop]),
            CompositeMode::SrcOver => Self::Group(vec![backdrop, source]),
            CompositeMode::DestOver => Self::Group(vec![source, backdrop]),
            CompositeMode::SrcIn => Self::Masked {
                visible: source,
                mask: backdrop,
            },
            CompositeMode::DestIn => Self::Masked {
                visible: backdrop,
                mask: source,
            },
            _ => match to_blend_mode(mode) {
                Some(blend) => Self::Blended {
                    backdrop,
                    blend,
                    source,
                },
                None => Self::Group(vec![backdrop, source]),
            },
        }
    }
}

impl CompositeMode {
    /// The blend mode of a layer.
    pub(crate) fn layer_blend(self) -> BlendMode {
        to_blend_mode(self).unwrap_or(BlendMode::Normal)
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
#[cfg_attr(test, derive(Debug))]
pub(crate) enum Instruction {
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

fn to_spread_method(extend: Extend) -> SpreadMethod {
    match extend {
        Extend::Repeat => SpreadMethod::Repeat,
        Extend::Reflect => SpreadMethod::Reflect,
        Extend::Pad | Extend::Unknown => SpreadMethod::Pad,
    }
}

/// Converts the paint graph of a glyph into instructions.
struct ColrBuilder<'a> {
    palette: Option<Palette<'a>>,
    outline_glyphs: GlyphOutlines<'a>,
    context_color: rgb::Color,
    clips: Vec<Vec<OutlinePath>>,
    stack: Vec<(Vec<Instruction>, bool)>,
    bounds: Option<Bounds>,
    layers: Vec<CompositeMode>,
    transforms: Vec<Matrix>,
    error: bool,
}

impl<'a> ColrBuilder<'a> {
    fn new(
        outline_glyphs: GlyphOutlines<'a>,
        palette: Option<Palette<'a>>,
        context_color: rgb::Color,
    ) -> Self {
        Self {
            palette,
            outline_glyphs,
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
            let [r, g, b, a] = self.palette.as_ref()?.rgba(palette_index)?;
            Some((
                rgb::Color::new(r, g, b),
                NormalizedF32::new(alpha * f32::from(a) / 255.0)?,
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
    fn push_transform(&mut self, transform: Matrix) {
        let Some(last) = self.transforms.last() else {
            self.error = true;
            return;
        };
        let new = last.pre_concat(transform);
        self.transforms.push(new);
    }

    fn pop_transform(&mut self) {
        if self.transforms.pop().is_none() {
            self.error = true;
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let mut builder = OutlineBuilder::new();
        let Some(outline) = self.outline_glyphs.get(glyph_id) else {
            self.error = true;
            return;
        };
        let drawn = outline.draw(&mut builder);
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

    fn push_clip_box(&mut self, clip_box: Bounds) {
        let mut builder = OutlineBuilder::new();
        builder.move_to(clip_box.left, clip_box.top);
        builder.line_to(clip_box.left, clip_box.bottom);
        builder.line_to(clip_box.right, clip_box.bottom);
        builder.line_to(clip_box.right, clip_box.top);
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
        // Composite operations wrap both operands in a SrcOver base layer.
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
