//! The content stream builder: the operators of one content stream and its resources.
//!
//! The builder keeps the graphics state of the surface (transform and `ExtGState`) apart from
//! the PDF operators: `push_transform`, `push_opacity` and similar only change the tracked
//! state, and the next drawn object writes `q`, `cm`, `gs`, its operators and `Q` together.
//! Objects that need no state change are drawn through a persistent root scope
//! (`q <root cm>`) that stays open between objects (`draw_rect` with an opaque RGB fill).
//!
//! Coordinates are computed in `f32`, like the numbers in the file.
//!
//! Glyph runs are written by the `text` child module: opaque solid RGB runs keep `q`, the
//! colour, `BT`, `Tr` and the font operator open between runs (`FastState`), other runs go
//! through `apply_isolated_op`.
//!
//! Marked content (`BDC`/`EMC`) is written around the objects drawn between
//! `start_marked_content_with_properties` and `end_marked_content`; it flushes the fast state.
//! The builder numbers the marked-content sequences of its stream.

use crate::geometry::matrix::{Bounds, Matrix};
use crate::geometry::{
    BezPath, Cap, Join, PathEl, Point, Shape, Size, Stroke as PathStroke, stroke,
};
use crate::pdf::color::{Color, ColorSpace, MaybeDeviceColorSpace, rgb};
use crate::pdf::configure::{PdfVersion, ValidationError};
use crate::pdf::graphics_state::{ExtGState, GraphicsStates};
use crate::pdf::image::Image;
use crate::pdf::mask::Mask;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{Fill, FillRule, InnerPaint, LineCap, LineJoin, Paint, Stroke};
use crate::pdf::pattern::{ShadingPattern, TilingPattern};
use crate::pdf::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::pdf::serialize::Serializer;
use crate::pdf::shading::ShadingFunction;
use crate::pdf::stream::Stream;
use crate::pdf::tagging::ContentTag;
use crate::pdf::writer::types::ColorSpaceOperand;
use crate::pdf::writer::{Content, Name, Ref};
use crate::pdf::xobject::{GroupColorSpace, XObject};

mod text;

/// The deepest `q` nesting that PDF/A allows.
const MAX_Q_DEPTH: usize = 28;

/// Persistent state of the root scope that is kept open between objects.
#[derive(Default)]
struct FastState {
    /// An open `q <root cm>` on the content.
    root_scope_open: bool,
    /// An open `BT` inside the root scope.
    in_text: bool,
    /// Whether the non-device RGB colour space was set in the root scope.
    fill_cs_emitted: bool,
    /// The last opaque RGB fill colour set in the root scope.
    fill_rgb: Option<rgb::Color>,
    /// The text rendering mode set inside the open `BT`.
    text_mode: Option<crate::pdf::writer::types::TextRenderingMode>,
}

/// A path segment in single precision.
#[derive(Clone, Copy)]
enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// The path as the drawing code sees it: coordinates in single precision, consecutive moves
/// collapsed, a missing leading move and the move after a close inserted, trailing moves
/// dropped.
fn segments(path: &BezPath) -> Vec<Seg> {
    let point = |p: Point| (p.x as f32, p.y as f32);
    let mut out: Vec<Seg> = Vec::new();
    let mut last_move = (0.0, 0.0);
    let mut move_required = true;
    for element in path.iter() {
        match element {
            PathEl::MoveTo(p) => {
                let (x, y) = point(p);
                if matches!(out.last(), Some(Seg::Move(..))) {
                    out.pop();
                }
                out.push(Seg::Move(x, y));
                last_move = (x, y);
                move_required = false;
            }
            PathEl::ClosePath => {
                if !out.is_empty() && !matches!(out.last(), Some(Seg::Close)) {
                    out.push(Seg::Close);
                }
                move_required = true;
            }
            other => {
                if move_required {
                    out.push(Seg::Move(last_move.0, last_move.1));
                    move_required = false;
                }
                match other {
                    PathEl::LineTo(p) => {
                        let (x, y) = point(p);
                        out.push(Seg::Line(x, y));
                    }
                    PathEl::QuadTo(a, b) => {
                        let (ax, ay) = point(a);
                        let (bx, by) = point(b);
                        out.push(Seg::Quad(ax, ay, bx, by));
                    }
                    PathEl::CurveTo(a, b, c) => {
                        let (ax, ay) = point(a);
                        let (bx, by) = point(b);
                        let (cx, cy) = point(c);
                        out.push(Seg::Cubic(ax, ay, bx, by, cx, cy));
                    }
                    PathEl::MoveTo(_) | PathEl::ClosePath => {}
                }
            }
        }
    }
    if matches!(out.last(), Some(Seg::Move(..))) {
        out.pop();
    }
    out
}

/// The box around all points of the path, control points included.
fn bounds_of(segs: &[Seg]) -> Option<Bounds> {
    let mut bounds: Option<Bounds> = None;
    let mut add = |x: f32, y: f32| {
        let point = Bounds::from_ltrb(x, y, x, y);
        match &mut bounds {
            Some(bounds) => bounds.expand(&point),
            None => bounds = Some(point),
        }
    };
    for seg in segs {
        match *seg {
            Seg::Move(x, y) | Seg::Line(x, y) => add(x, y),
            Seg::Quad(a, b, c, d) => {
                add(a, b);
                add(c, d);
            }
            Seg::Cubic(a, b, c, d, e, f) => {
                add(a, b);
                add(c, d);
                add(e, f);
            }
            Seg::Close => {}
        }
    }
    bounds.filter(|b| {
        b.left.is_finite() && b.top.is_finite() && b.right.is_finite() && b.bottom.is_finite()
    })
}

/// The box of the outline of the stroked path.
fn stroke_bounds(stroke_style: &Stroke, path: &BezPath) -> Option<Bounds> {
    let mut style = PathStroke::new(f64::from(stroke_style.width))
        .with_miter_limit(f64::from(stroke_style.miter_limit))
        .with_cap(match stroke_style.line_cap {
            LineCap::Butt => Cap::Butt,
            LineCap::Round => Cap::Round,
            LineCap::Square => Cap::Square,
        })
        .with_join(match stroke_style.line_join {
            LineJoin::Miter => Join::Miter,
            LineJoin::Round => Join::Round,
            LineJoin::Bevel => Join::Bevel,
        });
    if let Some(dash) = &stroke_style.dash {
        style = style.with_dashes(
            f64::from(dash.offset),
            dash.array.iter().map(|length| f64::from(*length)),
        );
    }
    let outline = stroke(path.iter(), &style, 0.1);
    if outline.is_empty() {
        return None;
    }
    Bounds::from_rect(outline.bounding_box())
}

/// Where a colour or pattern is set.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Fill,
    Stroke,
}

/// Either a device colour space (no resource) or the name of one in the dictionary.
enum ContentColorSpace {
    Device,
    Named(String),
}

/// The builder of one content stream.
pub(crate) struct ContentBuilder {
    resources: ResourceDictionaryBuilder,
    content: Content,
    validation_errors: Vec<ValidationError>,
    root_transform: Matrix,
    graphics_states: GraphicsStates,
    bbox: Option<Bounds>,
    uses_mask: bool,
    // The bounding box of a stream is only needed for form XObjects.
    bbox_important: bool,
    fast: FastState,
    cached_cid_font: Option<text::CachedCidFont>,
    cached_font_op: text::CachedFontOp,
    scratch: Vec<u8>,
    cid_scratch: Vec<u16>,
    binary_glyph_strings: bool,
    pub(crate) active_marked_content: bool,
    /// The number of marked-content sequences with an id in the stream.
    pub(crate) mcids: u32,
    /// The number of the content tag of the form XObject that the stream of a layer of a
    /// tagged page becomes.
    pub(crate) xobject_tag: Option<u32>,
    /// Whether the stream draws the text of a form field, which is drawn with device colours.
    pub(crate) active_variable_text: bool,
}

impl ContentBuilder {
    pub(crate) fn new(root_transform: Matrix, bbox_important: bool, ser: &Serializer) -> Self {
        Self {
            resources: ResourceDictionaryBuilder::new(),
            content: Content::with_settings(ser.chunk_settings),
            validation_errors: Vec::new(),
            root_transform,
            graphics_states: GraphicsStates::new(),
            bbox: None,
            uses_mask: false,
            bbox_important,
            fast: FastState::default(),
            cached_cid_font: None,
            cached_font_op: text::CachedFontOp::default(),
            scratch: Vec::new(),
            cid_scratch: Vec::new(),
            binary_glyph_strings: ser.settings.compress_content_streams
                && !ser.settings.ascii_compatible
                && !ser.chunk_settings.pretty,
            active_marked_content: false,
            mcids: 0,
            xobject_tag: None,
            active_variable_text: false,
        }
    }

    fn can_use_fast_state(&self) -> bool {
        !self.active_variable_text
            && self.graphics_states.cur().transform() == Matrix::IDENTITY
            && self.graphics_states.cur().ext_g_state().is_empty()
    }

    /// The colour space of a colour. Form fields prefer device colour spaces, because Adobe
    /// Acrobat does not render the appearance of text boxes and choice fields in interactive
    /// mode if they use another colour space. That is still PDF/A compliant because of the
    /// sRGB output intent.
    fn get_color_space(&self, ser: &mut Serializer, color: &Color) -> ColorSpace {
        if self.active_variable_text {
            color.color_space_prefer_device(ser)
        } else {
            color.color_space(ser)
        }
    }

    fn ensure_root_scope(&mut self) {
        if !self.fast.root_scope_open {
            self.content_save_state();
            if self.root_transform != Matrix::IDENTITY {
                self.content.transform(self.root_transform.pdf());
            }
            self.fast.root_scope_open = true;
        }
    }

    /// Ends the text object of the root scope.
    pub(crate) fn end_text_block(&mut self) {
        if self.fast.in_text {
            self.content.end_text();
            self.fast.in_text = false;
        }
    }

    /// Closes the root scope; the next object that needs it opens it again.
    pub(crate) fn flush_fast_state(&mut self) {
        if self.fast.in_text {
            self.content.end_text();
        }
        if self.fast.root_scope_open {
            self.content.restore_state();
        }
        self.fast = FastState::default();
    }

    fn content_save_state(&mut self) {
        self.content.save_state();
        if self.content.state_nesting_depth() > MAX_Q_DEPTH
            && !self
                .validation_errors
                .contains(&ValidationError::TooHighQNestingLevel)
        {
            self.validation_errors
                .push(ValidationError::TooHighQNestingLevel);
        }
    }

    pub(crate) fn finish(mut self, ser: &mut Serializer) -> Stream {
        self.flush_fast_state();
        let buf = self.content.finish();
        ser.register_limits(buf.limits());
        Stream {
            content: buf.into_vec(),
            bbox: self.bbox.unwrap_or(Bounds::UNIT),
            validation_errors: self.validation_errors,
            resources: self.resources.finish(),
            uses_mask: self.uses_mask,
            mcids: self.mcids,
            // A layer without marked content stays equal to other such layers.
            xobject_tag: self.xobject_tag.filter(|_| self.mcids > 0),
        }
    }

    /// Starts a marked-content sequence without properties.
    pub(crate) fn start_marked_content(&mut self, tag: Name<'_>) {
        self.flush_fast_state();
        self.active_marked_content = true;
        self.content.begin_marked_content(tag);
    }

    /// Starts a marked-content sequence with the properties of a content tag and an id.
    pub(crate) fn start_marked_content_with_properties(
        &mut self,
        version: PdfVersion,
        mcid: Option<u32>,
        tag: &ContentTag<'_>,
    ) {
        self.flush_fast_state();
        self.active_marked_content = true;
        let mut sequence = self
            .content
            .begin_marked_content_with_properties(tag.name());
        let mut properties = sequence.properties();
        if let Some(mcid) = mcid {
            properties.pair(Name(b"MCID"), i32::try_from(mcid).unwrap_or(i32::MAX));
        }
        // The page height comes from the transform of the root, like the layers' roots which
        // are not flipped.
        tag.write_properties(version, properties, self.root_transform.ty);
    }

    /// Ends the current marked-content sequence.
    pub(crate) fn end_marked_content(&mut self) {
        if !self.active_marked_content {
            return;
        }
        self.flush_fast_state();
        self.content.end_marked_content();
        self.active_marked_content = false;
    }

    /// The next marked-content id of this stream.
    pub(crate) fn alloc_mcid(&mut self) -> u32 {
        let id = self.mcids;
        self.mcids += 1;
        id
    }

    pub(crate) fn concat_transform(&mut self, transform: Matrix) {
        self.graphics_states.transform(transform);
    }

    fn cur_transform_with_root(&self) -> Matrix {
        self.root_transform.pre_concat(self.cur_transform())
    }

    pub(crate) fn cur_transform(&self) -> Matrix {
        self.graphics_states.cur().transform()
    }

    pub(crate) fn save_graphics_state(&mut self) {
        self.graphics_states.save_state();
    }

    pub(crate) fn restore_graphics_state(&mut self) {
        self.graphics_states.restore_state();
    }

    pub(crate) fn set_blend_mode(&mut self, blend_mode: crate::pdf::blend::BlendMode) {
        if blend_mode != crate::pdf::blend::BlendMode::Normal {
            self.graphics_states
                .combine(&ExtGState::new().blend_mode(blend_mode));
        }
    }

    /// Grows the bounding box of the stream by a box in surface coordinates before the
    /// current transform.
    pub(crate) fn expand_bbox(&mut self, bbox: Bounds) {
        let bbox = self.graphics_states.transform_bbox(bbox);
        match &mut self.bbox {
            Some(current) => current.expand(&bbox),
            None => self.bbox = Some(bbox),
        }
    }

    fn set_fill_opacity(&mut self, alpha: NormalizedF32) {
        if alpha.get() != 1.0 {
            self.graphics_states
                .combine(&ExtGState::new().non_stroking_alpha(alpha));
        }
    }

    fn set_stroke_opacity(&mut self, alpha: NormalizedF32) {
        if alpha.get() != 1.0 {
            self.graphics_states
                .combine(&ExtGState::new().stroking_alpha(alpha));
        }
    }

    /// Runs `op` between `q` and `Q` with the transform and graphics state of the surface
    /// applied; `prep` may change the tracked state first.
    fn apply_isolated_op(
        &mut self,
        ser: &mut Serializer,
        prep: impl FnOnce(&mut Self),
        op: impl FnOnce(&mut Self, &mut Serializer),
    ) {
        self.flush_fast_state();
        self.save_graphics_state();
        self.content_save_state();

        prep(self);

        let transform = self.cur_transform_with_root();
        if transform != Matrix::IDENTITY {
            self.content.transform(transform.pdf());
        }
        if !self.graphics_states.cur().ext_g_state().is_empty() {
            let state = self.graphics_states.cur().ext_g_state().clone();
            let object = state.register(ser);
            let name = self.resources.register(ResourceKind::ExtGState, object);
            self.content.set_parameters(Name(name.as_bytes()));
        }

        op(self, ser);

        self.content.restore_state();
        self.restore_graphics_state();
    }

    pub(crate) fn draw_path(
        &mut self,
        path: &BezPath,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
        ser: &mut Serializer,
    ) {
        let mut fill = fill.filter(|fill| !fill.paint.is_empty_gradient());
        let stroke = stroke.filter(|stroke| !stroke.paint.is_empty_gradient());
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let segs = segments(path);
        let Some(bounds) = bounds_of(&segs) else {
            return;
        };

        // Zero-size geometry is not drawn, except a dot with round caps.
        let degenerate = bounds.width() == 0.0 && bounds.height() == 0.0;
        if degenerate
            && stroke.is_none_or(|stroke| stroke.width == 0.0 || stroke.line_cap != LineCap::Round)
        {
            return;
        }
        // Some viewers fill zero-width shapes slightly, so a line is only stroked.
        let is_line = matches!(segs.as_slice(), [Seg::Move(..), Seg::Line(..)]);
        if bounds.width() == 0.0 || bounds.height() == 0.0 || is_line {
            if stroke.is_none() {
                return;
            }
            fill = None;
        }

        let bbox_important = self.bbox_important;
        let stroke_bbox = stroke.map(|stroke| {
            let solid = matches!(stroke.paint.0, InnerPaint::Color(_));
            if bbox_important || !solid {
                stroke_bounds(stroke, path).unwrap_or(bounds)
            } else {
                bounds
            }
        });

        self.apply_isolated_op(
            ser,
            |sb| {
                if let Some(fill) = fill {
                    sb.expand_bbox(bounds);
                    // Viewers treat the opacity of patterns inconsistently, so a pattern
                    // carries its own.
                    if !matches!(fill.paint.0, InnerPaint::Pattern(_)) {
                        sb.set_fill_opacity(fill.opacity);
                    }
                }
                if let (Some(stroke), Some(stroke_bbox)) = (stroke, stroke_bbox) {
                    sb.expand_bbox(stroke_bbox);
                    if !matches!(stroke.paint.0, InnerPaint::Pattern(_)) {
                        sb.set_stroke_opacity(stroke.opacity);
                    }
                }
            },
            |sb, ser| {
                if let Some(fill) = fill {
                    sb.set_fill_properties(bounds, fill, ser);
                }
                if let (Some(stroke), Some(stroke_bbox)) = (stroke, stroke_bbox) {
                    sb.set_stroke_properties(stroke_bbox, stroke, ser);
                }
                sb.write_segments(&segs);
                match (fill, stroke) {
                    (Some(fill), None) => match fill.rule {
                        FillRule::NonZero => sb.content.fill_nonzero(),
                        FillRule::EvenOdd => sb.content.fill_even_odd(),
                    },
                    (None, Some(_)) => sb.content.stroke(),
                    (Some(fill), Some(_)) => match fill.rule {
                        FillRule::NonZero => sb.content.fill_nonzero_and_stroke(),
                        FillRule::EvenOdd => sb.content.fill_even_odd_and_stroke(),
                    },
                    (None, None) => &mut sb.content,
                };
            },
        );
    }

    /// Draws an axis-aligned rectangle.
    pub(crate) fn draw_rect(
        &mut self,
        rect: Bounds,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
        ser: &mut Serializer,
    ) {
        let fill = fill.filter(|fill| !fill.paint.is_empty_gradient());
        let stroke = stroke.filter(|stroke| !stroke.paint.is_empty_gradient());
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let Some(fill) = fill.filter(|_| stroke.is_none()) else {
            // A rectangle with a stroke is a closed path.
            let (left, top) = (f64::from(rect.left), f64::from(rect.top));
            let (right, bottom) = (f64::from(rect.right), f64::from(rect.bottom));
            let mut path = BezPath::new();
            path.move_to(Point::new(left, top));
            path.line_to(Point::new(right, top));
            path.line_to(Point::new(right, bottom));
            path.line_to(Point::new(left, bottom));
            path.close_path();
            self.draw_path(&path, fill, stroke, ser);
            return;
        };
        if rect.width() == 0.0 || rect.height() == 0.0 {
            return;
        }
        if fill.opacity == NormalizedF32::ONE
            && self.can_use_fast_state()
            && let InnerPaint::Color(Color::Rgb(color)) = &fill.paint.0
        {
            match &mut self.bbox {
                Some(bbox) => bbox.expand(&rect),
                None => self.bbox = Some(rect),
            }
            self.end_text_block();
            self.ensure_root_scope();
            self.set_fast_rgb_fill(*color, ser);
            self.content
                .rect_path(rect.left, rect.top, rect.right, rect.bottom);
            match fill.rule {
                FillRule::NonZero => self.content.fill_nonzero(),
                FillRule::EvenOdd => self.content.fill_even_odd(),
            };
            return;
        }
        self.apply_isolated_op(
            ser,
            |sb| {
                sb.expand_bbox(rect);
                if !matches!(fill.paint.0, InnerPaint::Pattern(_)) {
                    sb.set_fill_opacity(fill.opacity);
                }
            },
            |sb, ser| {
                sb.set_fill_properties(rect, fill, ser);
                sb.content
                    .rect_path(rect.left, rect.top, rect.right, rect.bottom);
                match fill.rule {
                    FillRule::NonZero => sb.content.fill_nonzero(),
                    FillRule::EvenOdd => sb.content.fill_even_odd(),
                };
            },
        );
    }

    fn set_fast_rgb_fill(&mut self, color: rgb::Color, ser: &mut Serializer) {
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

    pub(crate) fn push_clip_path(&mut self, path: &BezPath, rule: FillRule) {
        self.flush_fast_state();
        self.content_save_state();
        let transform = self.cur_transform_with_root();
        let mapped: Vec<Seg> = segments(path)
            .into_iter()
            .map(|seg| map_segment(seg, transform))
            .collect();
        self.write_segments(&mapped);
        match rule {
            FillRule::NonZero => self.content.clip_nonzero(),
            FillRule::EvenOdd => self.content.clip_even_odd(),
        };
        self.content.end_path();
    }

    pub(crate) fn pop_clip_path(&mut self) {
        self.flush_fast_state();
        self.content.restore_state();
    }

    pub(crate) fn draw_xobject(
        &mut self,
        ser: &mut Serializer,
        x_object: XObject,
        state: &ExtGState,
    ) {
        let bbox = x_object.bbox();
        self.apply_isolated_op(
            ser,
            |sb| {
                sb.graphics_states.combine(state);
                sb.expand_bbox(bbox);
            },
            move |sb, ser| {
                let object = ser.register(x_object);
                let name = sb.resources.register(ResourceKind::XObject, object);
                sb.content.x_object(Name(name.as_bytes()));
            },
        );
    }

    /// Draws an XObject that was written elsewhere.
    pub(crate) fn draw_xobject_by_reference(
        &mut self,
        ser: &mut Serializer,
        bbox: Bounds,
        x_object: Ref,
    ) {
        self.apply_isolated_op(
            ser,
            |sb| sb.expand_bbox(bbox),
            move |sb, _| {
                let name = sb.resources.register(ResourceKind::XObject, x_object);
                sb.content.x_object(Name(name.as_bytes()));
            },
        );
    }

    pub(crate) fn draw_masked(&mut self, ser: &mut Serializer, mask: Mask, stream: Stream) {
        let state = ExtGState::new().mask(ser.register(mask));
        self.uses_mask = true;
        let x_object = XObject::new(stream, false, Some(GroupColorSpace::Rgb), None);
        self.draw_xobject(ser, x_object, &state);
    }

    pub(crate) fn draw_opacified(
        &mut self,
        ser: &mut Serializer,
        opacity: NormalizedF32,
        stream: Stream,
    ) {
        let state = ExtGState::new()
            .stroking_alpha(opacity)
            .non_stroking_alpha(opacity);
        self.draw_xobject(ser, XObject::new(stream, true, None, None), &state);
    }

    pub(crate) fn draw_isolated(&mut self, ser: &mut Serializer, stream: Stream) {
        self.draw_xobject(
            ser,
            XObject::new(stream, true, None, None),
            &ExtGState::new(),
        );
    }

    pub(crate) fn draw_image(&mut self, ser: &mut Serializer, image: Image, size: Size) {
        let (width, height) = (size.width as f32, size.height as f32);
        self.apply_isolated_op(
            ser,
            |sb| {
                // The image is one unit square, scaled to its size and flipped.
                sb.concat_transform(Matrix::from_row(width, 0.0, 0.0, -height, 0.0, height));
                sb.expand_bbox(Bounds::UNIT);
            },
            move |sb, ser| {
                let object = ser.register_image(image);
                let name = sb.resources.register(ResourceKind::XObject, object);
                sb.content.x_object(Name(name.as_bytes()));
            },
        );
    }

    pub(crate) fn draw_shading(&mut self, ser: &mut Serializer, shading: &ShadingFunction) {
        self.apply_isolated_op(
            ser,
            |_| {},
            move |sb, ser| {
                let object = ser.register(shading.clone());
                let name = sb.resources.register(ResourceKind::Shading, object);
                sb.content.shading(Name(name.as_bytes()));
            },
        );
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

    fn set_fill_properties(&mut self, bounds: Bounds, fill: &Fill, ser: &mut Serializer) {
        self.set_paint(Target::Fill, bounds, &fill.paint, fill.opacity, ser);
    }

    fn set_stroke_properties(&mut self, bounds: Bounds, stroke: &Stroke, ser: &mut Serializer) {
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

    /// Writes the path construction operators. PDF has no quadratic curves, so they are
    /// raised to cubic ones.
    fn write_segments(&mut self, segs: &[Seg]) {
        fn third(near: f32, far: f32) -> f32 {
            (near + far * 2.0) / 3.0
        }
        let mut previous = (0.0, 0.0);
        for seg in segs {
            match *seg {
                Seg::Move(x, y) => {
                    self.content.move_to(x, y);
                    previous = (x, y);
                }
                Seg::Line(x, y) => {
                    self.content.line_to(x, y);
                    previous = (x, y);
                }
                Seg::Quad(cx, cy, x, y) => {
                    self.content.cubic_to(
                        third(previous.0, cx),
                        third(previous.1, cy),
                        third(x, cx),
                        third(y, cy),
                        x,
                        y,
                    );
                    previous = (x, y);
                }
                Seg::Cubic(ax, ay, bx, by, x, y) => {
                    self.content.cubic_to(ax, ay, bx, by, x, y);
                    previous = (x, y);
                }
                Seg::Close => {
                    self.content.close_path();
                }
            }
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
            Color::Cmyk(color) => {
                let [c, m, y, k] = color.to_pdf_color();
                if fill {
                    content.set_fill_cmyk(c, m, y, k);
                } else {
                    content.set_stroke_cmyk(c, m, y, k);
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

fn map_segment(seg: Seg, transform: Matrix) -> Seg {
    let map = |x, y| transform.map(x, y);
    match seg {
        Seg::Move(x, y) => {
            let (x, y) = map(x, y);
            Seg::Move(x, y)
        }
        Seg::Line(x, y) => {
            let (x, y) = map(x, y);
            Seg::Line(x, y)
        }
        Seg::Quad(a, b, c, d) => {
            let (a, b) = map(a, b);
            let (c, d) = map(c, d);
            Seg::Quad(a, b, c, d)
        }
        Seg::Cubic(a, b, c, d, e, f) => {
            let (a, b) = map(a, b);
            let (c, d) = map(c, d);
            let (e, f) = map(e, f);
            Seg::Cubic(a, b, c, d, e, f)
        }
        Seg::Close => Seg::Close,
    }
}
