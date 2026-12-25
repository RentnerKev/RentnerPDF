//! Sets the colors, patterns and stroke properties of the content.

use super::ContentBuilder;
use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::color::{Color, ColorSpace, MaybeDeviceColorSpace, rgb};
use crate::pdf::graphics_state::ExtGState;
use crate::pdf::mask::Mask;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{Fill, InnerPaint, LineCap, LineJoin, Paint, Stroke};
use crate::pdf::pattern::{ShadingPattern, TilingPattern};
use crate::pdf::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::pdf::serialize::Serializer;
use crate::pdf::writer::types::ColorSpaceOperand;
use crate::pdf::writer::{Content, Name};

/// Where a colour or pattern is set.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Fill,
    Stroke,
}

/// Either a device colour space (no resource) or the name of one in the dictionary.
enum ContentColorSpace {
    Device,
    Named(String),
}

impl ContentBuilder {
    /// The colour space of a colour. Form fields prefer device colour spaces, because Adobe
    /// Acrobat does not render the appearance of text boxes and choice fields in interactive
    /// mode if they use another colour space. That is still PDF/A compliant because of the
    /// sRGB output intent.
    fn get_color_space(&self, ser: &mut Serializer, color: &Color) -> ColorSpace {
        if self.active_variable_text {
            color.color_space_prefer_device()
        } else {
            color.color_space(ser)
        }
    }

    pub(super) fn set_fill_opacity(&mut self, alpha: NormalizedF32) {
        if alpha.get() != 1.0 {
            self.graphics_states
                .combine(&ExtGState::new().non_stroking_alpha(alpha));
        }
    }

    pub(super) fn set_stroke_opacity(&mut self, alpha: NormalizedF32) {
        if alpha.get() != 1.0 {
            self.graphics_states
                .combine(&ExtGState::new().stroking_alpha(alpha));
        }
    }

    pub(super) fn set_fast_rgb_fill(&mut self, color: rgb::Color, ser: &mut Serializer) {
        if self.fast.fill_rgb == Some(color) {
            return;
        }
        if ser.settings.no_device_cs {
            if !self.fast.fill_cs_emitted {
                let space = self.content_color_space(ser, rgb::color_space(true));
                if let ContentColorSpace::Named(name) = space {
                    self.content.set_fill_color_space(Name(name.as_bytes()));
                }
                self.fast.fill_cs_emitted = true;
            }
            self.content.set_fill_color(color.to_pdf_color());
        } else {
            let [r, g, b] = color.to_pdf_color();
            self.content.set_fill_rgb(r, g, b);
        }
        self.fast.fill_rgb = Some(color);
    }

    fn content_color_space(
        &mut self,
        ser: &mut Serializer,
        space: ColorSpace,
    ) -> ContentColorSpace {
        match ser.register_color_space(space) {
            MaybeDeviceColorSpace::ColorSpace(object) => {
                ContentColorSpace::Named(self.resources.register(ResourceKind::ColorSpace, object))
            }
            MaybeDeviceColorSpace::DeviceGray
            | MaybeDeviceColorSpace::DeviceRgb
            | MaybeDeviceColorSpace::DeviceCmyk => ContentColorSpace::Device,
        }
    }

    fn set_solid(&mut self, target: Target, space: ContentColorSpace, color: &Color) {
        set_solid_color(&mut self.content, target, &space, color);
    }

    fn set_pattern(&mut self, target: Target, name: &str) {
        match target {
            Target::Fill => {
                self.content
                    .set_fill_color_space(ColorSpaceOperand::Pattern);
                self.content.set_fill_pattern([], Name(name.as_bytes()));
            }
            Target::Stroke => {
                self.content
                    .set_stroke_color_space(ColorSpaceOperand::Pattern);
                self.content.set_stroke_pattern([], Name(name.as_bytes()));
            }
        }
    }

    /// Sets the colour, gradient or pattern that paints.
    fn set_paint(
        &mut self,
        target: Target,
        bounds: Bounds,
        paint: &Paint,
        opacity: NormalizedF32,
        ser: &mut Serializer,
    ) {
        let (properties, transform) = match &paint.0 {
            InnerPaint::Color(color) => {
                let space = self.get_color_space(ser, color);
                let space = self.content_color_space(ser, space);
                self.set_solid(target, space, color);
                return;
            }
            InnerPaint::LinearGradient(gradient) => gradient.gradient_properties(bounds),
            InnerPaint::RadialGradient(gradient) => gradient.gradient_properties(),
            InnerPaint::SweepGradient(gradient) => gradient.gradient_properties(bounds),
            InnerPaint::ConicGradient(gradient) => gradient.gradient_properties(bounds),
            InnerPaint::Pattern(pattern) => {
                let transform = Matrix::from_affine(pattern.transform)
                    .post_concat(self.cur_transform_with_root());
                let tiling = TilingPattern::new(
                    pattern.stream.clone(),
                    transform,
                    opacity,
                    pattern.width,
                    pattern.height,
                    ser,
                );
                let object = ser.register(tiling);
                let name = self.resources.register(ResourceKind::Pattern, object);
                self.set_pattern(target, &name);
                return;
            }
        };
        if let Some((color, opacity)) = properties.single_stop_color() {
            // A gradient with one stop is a solid colour.
            self.set_fill_opacity(opacity);
            let space = self.get_color_space(ser, color);
            let space = self.content_color_space(ser, space);
            self.set_solid(target, space, color);
            return;
        }
        let mask = Mask::from_shading(properties.clone(), transform, bounds, ser);
        let pattern = ShadingPattern::new(
            properties,
            self.cur_transform_with_root().pre_concat(transform),
        );
        let object = ser.register(pattern);
        let name = self.resources.register(ResourceKind::Pattern, object);
        if let Some(mask) = mask {
            let state = ExtGState::new().mask(ser.register(mask));
            self.uses_mask = true;
            let object = state.register(ser);
            let state_name = self.resources.register(ResourceKind::ExtGState, object);
            self.content.set_parameters(Name(state_name.as_bytes()));
        }
        self.set_pattern(target, &name);
    }

    pub(super) fn set_fill_properties(
        &mut self,
        bounds: Bounds,
        fill: &Fill,
        ser: &mut Serializer,
    ) {
        self.set_paint(Target::Fill, bounds, &fill.paint, fill.opacity, ser);
    }

    pub(super) fn set_stroke_properties(
        &mut self,
        bounds: Bounds,
        stroke: &Stroke,
        ser: &mut Serializer,
    ) {
        self.set_paint(Target::Stroke, bounds, &stroke.paint, stroke.opacity, ser);
        // Only values that differ from the PDF defaults are written.
        if stroke.width != 1.0 {
            self.content.set_line_width(stroke.width);
        }
        if stroke.miter_limit != 10.0 {
            self.content.set_miter_limit(stroke.miter_limit);
        }
        if stroke.line_cap != LineCap::Butt {
            self.content.set_line_cap(stroke.line_cap.to_pdf());
        }
        if stroke.line_join != LineJoin::Miter {
            self.content.set_line_join(stroke.line_join.to_pdf());
        }
        if let Some(dash) = &stroke.dash {
            self.content
                .set_dash_pattern(dash.array.iter().copied(), dash.offset);
        }
    }
}

/// Sets the colour of fills or strokes in a colour space.
fn set_solid_color(
    content: &mut Content,
    target: Target,
    space: &ContentColorSpace,
    color: &Color,
) {
    let fill = target == Target::Fill;
    match space {
        ContentColorSpace::Device => match color {
            Color::Rgb(color) => {
                let [r, g, b] = color.to_pdf_color();
                if fill {
                    content.set_fill_rgb(r, g, b);
                } else {
                    content.set_stroke_rgb(r, g, b);
                }
            }
            Color::Luma(color) => {
                if fill {
                    content.set_fill_gray(color.to_pdf_color());
                } else {
                    content.set_stroke_gray(color.to_pdf_color());
                }
            }
        },
        ContentColorSpace::Named(name) => {
            if fill {
                content.set_fill_color_space(Name(name.as_bytes()));
                content.set_fill_color(color.pdf_components());
            } else {
                content.set_stroke_color_space(Name(name.as_bytes()));
                content.set_stroke_color(color.pdf_components());
            }
        }
    }
}

/// Sets the fill colour of a content stream that no `ContentBuilder` builds.
pub(crate) fn write_fill_color(
    content: &mut Content,
    ser: &mut Serializer,
    resources: &mut ResourceDictionaryBuilder,
    space: ColorSpace,
    color: &Color,
) {
    let space = match ser.register_color_space(space) {
        MaybeDeviceColorSpace::ColorSpace(object) => {
            ContentColorSpace::Named(resources.register(ResourceKind::ColorSpace, object))
        }
        MaybeDeviceColorSpace::DeviceGray
        | MaybeDeviceColorSpace::DeviceRgb
        | MaybeDeviceColorSpace::DeviceCmyk => ContentColorSpace::Device,
    };
    set_solid_color(content, Target::Fill, &space, color);
}
