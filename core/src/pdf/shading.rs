//! Gradients as PDF shadings.
//!
//! A gradient with the `Pad` spread method is an axial (linear) or radial shading whose colour
//! is an exponential function (two stops) or a stitching function (more). The repeat and
//! reflect spread methods of linear gradients, and sweep gradients, become a function-based
//! shading whose colour is a PostScript calculator function; these are prohibited by PDF/A-1
//! and reported as `ValidationError::ContainsPostScript`. Conic gradients are meshes ([`conic`]).
//!
//! A gradient whose stops have opacities below one is drawn through a luminosity soft mask
//! made from the same shading with the opacities as grey values (`Mask::from_shading`). Soft
//! shadows are masks, too ([`blur`]).

mod blur;
mod conic;

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::geometry::Point;
use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::color::{Color, luma};
use crate::pdf::configure::ValidationError;
use crate::pdf::mask::{Mask, MaskType};
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{LinearGradient, RadialGradient, SpreadMethod, Stop, SweepGradient};
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::stream::{Stream, StreamBuilder};
use crate::pdf::writer::types::{FunctionShadingType, PostScriptOp};
use crate::pdf::writer::{Buf, Chunk, Finish, Name, Primitive, Ref};
use crate::pdf::xobject::GroupColorSpace;
use crate::shadow::BlurredBox;

/// Axial and radial shadings.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct RadialAxialGradient {
    pub(crate) coords: Vec<f32>,
    pub(crate) radial: bool,
    pub(crate) stops: Vec<Stop>,
    pub(crate) anti_alias: bool,
}

impl Eq for RadialAxialGradient {}

impl Hash for RadialAxialGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in &self.coords {
            value.to_bits().hash(state);
        }
        self.radial.hash(state);
        self.stops.hash(state);
        self.anti_alias.hash(state);
    }
}

/// A gradient that is computed by a PostScript function: a linear gradient that repeats or
/// reflects, or a sweep gradient.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct PostScriptGradient {
    pub(crate) min: f32,
    pub(crate) max: f32,
    /// The centre of a sweep gradient; `None` for a linear gradient.
    pub(crate) sweep_center: Option<(f32, f32)>,
    pub(crate) stops: Vec<Stop>,
    pub(crate) domain: Bounds,
    pub(crate) spread_method: SpreadMethod,
    pub(crate) anti_alias: bool,
}

impl Eq for PostScriptGradient {}

impl Hash for PostScriptGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.min.to_bits().hash(state);
        self.max.to_bits().hash(state);
        self.sweep_center
            .map(|(x, y)| (x.to_bits(), y.to_bits()))
            .hash(state);
        self.stops.hash(state);
        self.domain.hash(state);
        self.spread_method.hash(state);
        self.anti_alias.hash(state);
    }
}

#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub(crate) enum GradientProperties {
    RadialAxial(RadialAxialGradient),
    PostScript(PostScriptGradient),
    /// Once around the origin.
    Conic(Vec<Stop>),
}

impl GradientProperties {
    fn stops(&self) -> &[Stop] {
        match self {
            Self::RadialAxial(gradient) => &gradient.stops,
            Self::PostScript(gradient) => &gradient.stops,
            Self::Conic(stops) => stops,
        }
    }

    /// A gradient with one stop is a solid colour.
    pub(crate) fn single_stop_color(&self) -> Option<(&Color, NormalizedF32)> {
        match self.stops() {
            [stop] => Some((&stop.color, stop.opacity)),
            _ => None,
        }
    }

    pub(crate) fn has_opacity(&self) -> bool {
        self.stops()
            .iter()
            .any(|stop| stop.opacity != NormalizedF32::ONE)
    }
}

/// The box that a repeating shading must cover once `transform` is applied.
fn expanded_bbox(mut bbox: Bounds, transform: Matrix) -> Bounds {
    if let Some(inverse) = transform.invert() {
        bbox.expand(&bbox.transform(inverse));
    }
    bbox
}

fn distance(start: (f32, f32), end: (f32, f32)) -> f32 {
    let (dx, dy) = (start.0 - end.0, start.1 - end.1);
    let squared = dx * dx + dy * dy;
    if squared.is_finite() {
        squared.sqrt()
    } else {
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        (dx * dx + dy * dy).sqrt() as f32
    }
}

/// The rotation that puts the gradient line on the x axis, and its start and end on it.
fn point_transform(start: Point, end: Point) -> (Matrix, f32, f32) {
    let (x1, y1) = (start.x as f32, start.y as f32);
    let (x2, y2) = (end.x as f32, end.y as f32);
    let length = distance((x1, y1), (x2, y2));
    let angle = (y2 - y1).atan2(x2 - x1).to_degrees();
    (Matrix::from_rotate_at(angle, x1, y1), x1, x1 + length)
}

impl LinearGradient {
    pub(crate) fn gradient_properties(&self, bbox: Bounds) -> (GradientProperties, Matrix) {
        let transform = Matrix::from_affine(self.transform);
        if self.spread_method == SpreadMethod::Pad {
            return (
                GradientProperties::RadialAxial(RadialAxialGradient {
                    coords: vec![self.x1, self.y1, self.x2, self.y2],
                    radial: false,
                    stops: self.stops.clone(),
                    anti_alias: self.anti_alias,
                }),
                transform,
            );
        }
        let start = Point::new(f64::from(self.x1), f64::from(self.y1));
        let end = Point::new(f64::from(self.x2), f64::from(self.y2));
        let (rotation, min, max) = point_transform(start, end);
        let combined = transform.pre_concat(rotation);
        (
            GradientProperties::PostScript(PostScriptGradient {
                min,
                max,
                sweep_center: None,
                stops: self.stops.clone(),
                domain: expanded_bbox(bbox, combined),
                spread_method: self.spread_method,
                anti_alias: self.anti_alias,
            }),
            combined,
        )
    }
}

impl SweepGradient {
    pub(crate) fn gradient_properties(&self, bbox: Bounds) -> (GradientProperties, Matrix) {
        let transform = Matrix::from_affine(self.transform);
        (
            GradientProperties::PostScript(PostScriptGradient {
                min: self.start_angle,
                max: self.end_angle,
                sweep_center: Some((self.cx, self.cy)),
                stops: self.stops.clone(),
                domain: expanded_bbox(bbox, transform),
                spread_method: self.spread_method,
                anti_alias: self.anti_alias,
            }),
            transform,
        )
    }
}

impl RadialGradient {
    pub(crate) fn gradient_properties(&self) -> (GradientProperties, Matrix) {
        // Other spread methods are not supported; the gradient pads.
        (
            GradientProperties::RadialAxial(RadialAxialGradient {
                coords: vec![self.fx, self.fy, self.fr, self.cx, self.cy, self.cr],
                radial: true,
                stops: self.stops.clone(),
                anti_alias: self.anti_alias,
            }),
            Matrix::from_affine(self.transform),
        )
    }
}

#[derive(Debug, Hash, Eq, PartialEq)]
struct Repr {
    properties: GradientProperties,
    /// Whether the function yields the opacities of the stops (grey) instead of colours.
    use_opacities: bool,
}

/// A shading with its functions.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub(crate) struct ShadingFunction(Arc<Repr>);

impl ShadingFunction {
    pub(crate) fn new(properties: GradientProperties, use_opacities: bool) -> Self {
        Self(Arc::new(Repr {
            properties,
            use_opacities,
        }))
    }
}

impl Mask {
    /// A luminosity mask from the opacities of a gradient; `None` if all stops are opaque.
    pub(crate) fn from_shading(
        properties: GradientProperties,
        transform: Matrix,
        bbox: Bounds,
        ser: &mut Serializer,
    ) -> Option<Self> {
        if !properties.has_opacity() {
            return None;
        }
        let shading = ShadingFunction::new(properties, true);
        let stream = {
            let mut builder = StreamBuilder::new(ser, Matrix::IDENTITY);
            let mut surface = builder.surface();
            surface.push_matrix(transform);
            surface.draw_shading(&shading);
            surface.pop();
            surface.finish();
            builder.finish()
        };
        Some(Self::from_grey(stream, bbox))
    }

    /// A luminosity mask that is as strong as a blurred box. An inverse one is as strong as
    /// what the box leaves of `area`.
    pub(crate) fn from_blur(
        shape: BlurredBox,
        inverse: bool,
        area: Bounds,
        ser: &mut Serializer,
    ) -> Self {
        let bbox = if inverse {
            // Without the rounding errors that would tell equal shadows apart.
            let edge = |value: f32, margin| (value * 256.0).round() / 256.0 + margin;
            Bounds::from_ltrb(
                edge(area.left, -1.0),
                edge(area.top, -1.0),
                edge(area.right, 1.0),
                edge(area.bottom, 1.0),
            )
        } else {
            let reach = shape.reach();
            Bounds::from_ltrb(-reach, -reach, shape.width + reach, shape.height + reach)
        };
        let stream = {
            let mut builder = StreamBuilder::new(ser, Matrix::IDENTITY);
            let mut surface = builder.surface();
            blur::draw(&mut surface, shape, inverse, bbox);
            surface.finish();
            builder.finish()
        };
        Self::from_grey(stream, bbox)
    }

    fn from_grey(stream: Stream, bbox: Bounds) -> Self {
        let mut mask = Self::new(stream, MaskType::Luminosity);
        mask.custom_bbox = Some(bbox);
        mask.group_color_space = GroupColorSpace::Luma;
        mask
    }
}

impl Cacheable for ShadingFunction {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let use_opacities = self.0.use_opacities;
        let first_color = self.0.properties.stops().first().map(|stop| stop.color);
        let space = if use_opacities {
            luma::color_space(ser.settings.no_device_cs)
        } else {
            match first_color {
                Some(color) => color.color_space(ser),
                None => luma::color_space(ser.settings.no_device_cs),
            }
        };
        let mut chunk = ser.new_chunk();
        let mut stream_chunk = ser.new_chunk();
        match &self.0.properties {
            GradientProperties::RadialAxial(gradient) => {
                let space = ser.register_color_space(space);
                let function = axial_radial_function(gradient, use_opacities, &mut chunk, ser);
                let mut shading = chunk.function_shading(root);
                shading.shading_type(if gradient.radial {
                    FunctionShadingType::Radial
                } else {
                    FunctionShadingType::Axial
                });
                space.write(shading.insert(Name(b"ColorSpace")));
                shading.anti_alias(gradient.anti_alias);
                shading.function(function);
                shading.coords(gradient.coords.iter().copied());
                shading.extend([true, true]);
                shading.finish();
            }
            GradientProperties::PostScript(gradient) => {
                let location = ser.location;
                ser.register_validation_error(ValidationError::ContainsPostScript(location));
                let space = ser.register_color_space(space);
                let function = postscript_function(gradient, use_opacities, &mut stream_chunk, ser);
                let domain = gradient.domain;
                let mut shading = chunk.function_shading(root);
                shading.shading_type(FunctionShadingType::Function);
                space.write(shading.insert(Name(b"ColorSpace")));
                // The identity matrix is written because Ghostscript treats the entry as
                // mandatory.
                shading.matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                shading.anti_alias(gradient.anti_alias);
                shading.function(function);
                shading.domain([domain.left, domain.right, domain.top, domain.bottom]);
                shading.finish();
            }
            GradientProperties::Conic(stops) => {
                let space = ser.register_color_space(space);
                conic::write(root, stops, use_opacities, space, &mut stream_chunk, ser);
            }
        }
        ser.chunk(Section::ShadingFunctions).extend(&chunk);
        ser.chunk(Section::ShadingFunctionStreams)
            .extend(&stream_chunk);
    }
}

/// The stops with an extra stop at each end of the gradient line that does not have one.
fn padded_stops(stops: &[Stop]) -> Vec<Stop> {
    let mut stops = stops.to_vec();
    if let Some(first) = stops.first()
        && first.offset.get() != 0.0
    {
        let mut stop = first.clone();
        stop.offset = NormalizedF32::ZERO;
        stops.insert(0, stop);
    }
    if let Some(last) = stops.last()
        && last.offset.get() != 1.0
    {
        let mut stop = last.clone();
        stop.offset = NormalizedF32::ONE;
        stops.push(stop);
    }
    stops
}

/// `value` as a fraction of `range` in 16 bits.
fn quantize(value: f64, [low, high]: [f32; 2]) -> [u8; 2] {
    let share = (value - f64::from(low)) / f64::from(high - low);
    ((share.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16).to_be_bytes()
}

fn stop_components(stop: &Stop, use_opacities: bool) -> Vec<f32> {
    if use_opacities {
        vec![stop.opacity.get()]
    } else {
        stop.color.pdf_components()
    }
}

fn axial_radial_function(
    gradient: &RadialAxialGradient,
    use_opacities: bool,
    chunk: &mut Chunk,
    ser: &mut Serializer,
) -> Ref {
    let stops = padded_stops(&gradient.stops);
    match stops.as_slice() {
        [first, second] => exponential(
            stop_components(first, use_opacities),
            stop_components(second, use_opacities),
            chunk,
            ser,
        ),
        _ => stitching(&stops, use_opacities, chunk, ser),
    }
}

fn exponential(c0: Vec<f32>, c1: Vec<f32>, chunk: &mut Chunk, ser: &mut Serializer) -> Ref {
    let root = ser.new_ref();
    let components = c0.len().min(c1.len());
    let mut function = chunk.exponential_function(root);
    function.range([0.0, 1.0].repeat(components));
    function.c0(c0);
    function.c1(c1);
    function.domain([0.0, 1.0]);
    function.n(1.0);
    function.finish();
    root
}

fn stitching(stops: &[Stop], use_opacities: bool, chunk: &mut Chunk, ser: &mut Serializer) -> Ref {
    let root = ser.new_ref();
    let mut functions = Vec::new();
    let mut bounds = Vec::new();
    let mut encode = Vec::new();
    let mut components = 0;
    for pair in stops.windows(2) {
        let (first, second) = (&pair[0], &pair[1]);
        bounds.push(second.offset.get());
        let c0 = stop_components(first, use_opacities);
        let c1 = stop_components(second, use_opacities);
        components = c0.len();
        functions.push(exponential(c0, c1, chunk, ser));
        encode.extend([0.0, 1.0]);
    }
    bounds.pop();
    let mut function = chunk.stitching_function(root);
    function.domain([0.0, 1.0]);
    function.range([0.0, 1.0].repeat(components));
    function.functions(functions);
    function.bounds(bounds);
    function.encode(encode);
    function.finish();
    root
}

/// A PostScript calculator program, written by [`encode_procedure`].
enum Ps {
    Int(i32),
    Real(f32),
    Op(PostScriptOp),
    If(Vec<Ps>),
    IfElse(Vec<Ps>, Vec<Ps>),
}

use PostScriptOp as Op;

fn encode_procedure(program: &[Ps], out: &mut Buf) {
    out.raw(b"{ ");
    for item in program {
        match item {
            Ps::Int(value) => value.write_to(out),
            Ps::Real(value) => value.write_to(out),
            Ps::Op(op) => out.raw(op.token()),
            Ps::If(body) => {
                encode_procedure(body, out);
                out.raw(b" if");
            }
            Ps::IfElse(valid, invalid) => {
                encode_procedure(valid, out);
                out.raw(b" ");
                encode_procedure(invalid, out);
                out.raw(b" ifelse");
            }
        }
        out.raw(b" ");
    }
    out.raw(b"}");
}

fn real(value: f32) -> Ps {
    Ps::Real(value)
}

fn postscript_function(
    gradient: &PostScriptGradient,
    use_opacities: bool,
    chunk: &mut Chunk,
    ser: &mut Serializer,
) -> Ref {
    let root = ser.new_ref();
    let mut code = match gradient.sweep_center {
        // Stack: x y. The y coordinate is ignored; the gradient transform accounts for it.
        None => vec![Ps::Op(Op::Pop)],
        Some((cx, cy)) => sweep_angle(cx, cy),
    };
    encode_spread_method(
        gradient.min,
        gradient.max,
        &mut code,
        gradient.spread_method,
    );
    encode_postscript_stops(
        &gradient.stops,
        gradient.min,
        gradient.max,
        &mut code,
        use_opacities,
    );

    let mut encoded = Buf::default();
    encode_procedure(&code, &mut encoded);
    ser.register_limits(encoded.limits());
    let bytes = encoded.into_vec();
    let filtered = ser.filter_stream_content(&bytes);
    let mut function = chunk.post_script_function(root, filtered.data());
    filtered.write_filters(&mut function);
    let domain = gradient.domain;
    function.domain([domain.left, domain.right, domain.top, domain.bottom]);
    if use_opacities {
        function.range([0.0, 1.0]);
    } else {
        function.range([0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
    }
    function.finish();
    root
}

/// The code that turns `x y` into the angle around the centre, in degrees.
fn sweep_angle(cx: f32, cy: f32) -> Vec<Ps> {
    vec![
        // Shift by the centre, so that the gradient starts from it.
        real(cy),
        Ps::Op(Op::Sub),
        Ps::Op(Op::Exch),
        // y x
        real(cx),
        Ps::Op(Op::Sub),
        // x must never be 0.
        Ps::Op(Op::Dup),
        Ps::Op(Op::Dup),
        real(0.0001),
        Ps::Op(Op::Lt),
        Ps::Op(Op::Exch),
        real(-0.0001),
        Ps::Op(Op::Gt),
        Ps::Op(Op::And),
        Ps::If(vec![Ps::Op(Op::Pop), real(0.0001)]),
        Ps::Op(Op::Atan),
    ]
}

/// Maps `x` into the gradient line `[min, max]` for the repeat and reflect spread methods.
fn encode_spread_method(min: f32, max: f32, code: &mut Vec<Ps>, spread_method: SpreadMethod) {
    if spread_method == SpreadMethod::Pad {
        return;
    }
    let length = max - min;
    // n = x - min; i = floor(n / length); o = n - i * length; with reflect, o = length - o for
    // odd i (`abs(i) % 2 > 0`, as Skia does); x_new = min + o.
    code.extend([
        // x
        real(length),
        real(min),
        // x length min
        Ps::Int(2),
        Ps::Op(Op::Index),
        Ps::Int(1),
        Ps::Op(Op::Index),
        Ps::Op(Op::Sub),
        // x length min n
        Ps::Op(Op::Dup),
        Ps::Int(3),
        Ps::Op(Op::Index),
        Ps::Op(Op::Div),
        Ps::Op(Op::Floor),
        // x length min n i
        Ps::Op(Op::Exch),
        Ps::Int(1),
        Ps::Op(Op::Index),
        Ps::Int(4),
        Ps::Op(Op::Index),
        Ps::Op(Op::Mul),
        Ps::Op(Op::Sub),
        // x length min i o
        Ps::Op(Op::Exch),
        Ps::Op(Op::Cvi),
        Ps::Op(Op::Abs),
        Ps::Int(2),
        Ps::Op(Op::Mod),
        Ps::Int(0),
        Ps::Op(Op::Gt),
    ]);
    code.push(if spread_method == SpreadMethod::Reflect {
        Ps::If(vec![
            Ps::Int(2),
            Ps::Op(Op::Index),
            Ps::Op(Op::Exch),
            Ps::Op(Op::Sub),
        ])
    } else {
        Ps::Op(Op::Pop)
    });
    code.extend([
        // x length min o
        Ps::Op(Op::Add),
        Ps::Int(3),
        Ps::Int(1),
        Ps::Op(Op::Roll),
        // x_new x length
        Ps::Op(Op::Pop),
        Ps::Op(Op::Pop),
    ]);
}

/// The most nested `ifelse` levels viewers accept are 100 (MuPDF), 128 (Chrome) and 256
/// (Acrobat), so longer stop lists are sampled down.
const MAX_POSTSCRIPT_STOPS: usize = 97;

fn trim_stops(stops: &[Stop]) -> Vec<Stop> {
    let factor = stops.len() as f32 / MAX_POSTSCRIPT_STOPS as f32;
    let mut position: f32 = 0.0;
    let mut trimmed = Vec::new();
    while let Some(stop) = stops.get(position.round() as usize) {
        trimmed.push(stop.clone());
        position += factor;
    }
    trimmed
}

fn encode_postscript_stops(
    stops: &[Stop],
    min: f32,
    max: f32,
    code: &mut Vec<Ps>,
    use_opacities: bool,
) {
    let mut stops = if stops.len() > MAX_POSTSCRIPT_STOPS {
        trim_stops(stops)
    } else {
        stops.to_vec()
    };
    // The algorithm needs stops at both ends.
    if let Some(first) = stops.first() {
        let mut stop = first.clone();
        stop.offset = NormalizedF32::ZERO;
        stops.insert(0, stop);
    }
    if let Some(last) = stops.last() {
        let mut stop = last.clone();
        stop.offset = NormalizedF32::ONE;
        stops.push(stop);
    }
    encode_stops(&stops, min, max, code, use_opacities);
}

fn encode_two_stops(c0: &[f32], c1: &[f32], min: f32, max: f32, code: &mut Vec<Ps>) {
    if min == max {
        code.push(Ps::Op(Op::Pop));
        code.extend(c0.iter().map(|value| real(*value)));
        return;
    }
    // Normalize x to 0..1.
    code.extend([
        real(min),
        Ps::Op(Op::Sub),
        real(max),
        real(min),
        Ps::Op(Op::Sub),
        Ps::Op(Op::Div),
    ]);
    for (index, (from, to)) in c0.iter().zip(c1).enumerate() {
        // Each component is c0 + x * (c1 - c0).
        code.extend([
            Ps::Int(i32::try_from(index).unwrap_or(0)),
            Ps::Op(Op::Index),
            real(*from),
            Ps::Op(Op::Exch),
            real(*to),
            real(*from),
            Ps::Op(Op::Sub),
            Ps::Op(Op::Mul),
            Ps::Op(Op::Add),
        ]);
    }
    // Remove x from below the components.
    code.extend([
        Ps::Int(i32::try_from(c0.len() + 1).unwrap_or(0)),
        Ps::Int(-1),
        Ps::Op(Op::Roll),
        Ps::Op(Op::Pop),
    ]);
}

fn encode_stops(stops: &[Stop], min: f32, max: f32, code: &mut Vec<Ps>, use_opacities: bool) {
    match stops {
        [] => {}
        [stop] => {
            if use_opacities {
                code.push(real(stop.opacity.get()));
            } else {
                code.extend(stop.color.pdf_components().into_iter().map(real));
            }
        }
        [first, second, ..] => {
            let length = max - min;
            let stops_min = min + length * first.offset.get();
            let stops_max = min + length * second.offset.get();
            let mut if_stops = Vec::new();
            encode_two_stops(
                &stop_components(first, use_opacities),
                &stop_components(second, use_opacities),
                stops_min,
                stops_max,
                &mut if_stops,
            );
            let mut else_stops = Vec::new();
            encode_stops(&stops[1..], min, max, &mut else_stops, use_opacities);
            code.extend([
                Ps::Op(Op::Dup),
                real(stops_max),
                Ps::Op(Op::Le),
                Ps::IfElse(if_stops, else_stops),
            ]);
        }
    }
}
