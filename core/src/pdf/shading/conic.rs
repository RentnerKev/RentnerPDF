//! Conic gradients as Coons patch meshes (ISO 32000-1, 8.7.4.5.7).
//!
//! The patches are sectors of the unit circle: one side of each has no length and lies in the
//! centre, the opposite one follows the circle, and the colour changes from one straight side
//! to the other. Unlike a function of the angle, which needs a PostScript calculator, a mesh
//! is allowed in every PDF/A level and cheap to draw, and readers have known it since PDF 1.3.
//!
//! The transform holds the size, so that all gradients with the same stops share one mesh.

use super::{GradientProperties, padded_stops, stop_components};
use crate::geometry::matrix::{Bounds, Matrix};
use crate::math::{sin_cos_degrees, tan_degrees};
use crate::pdf::color::MaybeDeviceColorSpace;
use crate::pdf::paint::{ConicGradient, Stop};
use crate::pdf::serialize::Serializer;
use crate::pdf::writer::{Chunk, Finish, Name, Ref};

/// Within this angle the points of a cubic Bézier curve are spread evenly enough along the
/// circle: the colours are off by less than a thousandth of the way between two stops.
const MAX_SECTOR: f64 = 30.0;
/// A little more than 1, because the curves of the sectors leave the circle a little.
const MARGIN: f32 = 1.001;
const COORDINATES: [f32; 2] = [-1.0, 1.0];
const COMPONENTS: [f32; 2] = [0.0, 1.0];

impl ConicGradient {
    /// The mesh and its transform for an object with the bounds `bbox`.
    pub(crate) fn gradient_properties(&self, bbox: Bounds) -> (GradientProperties, Matrix) {
        let transform = Matrix::from_affine(self.transform);
        let area = transform
            .invert()
            .map_or(bbox, |inverse| bbox.transform(inverse));
        let x = area.left.abs().max(area.right.abs());
        let y = area.top.abs().max(area.bottom.abs());
        let radius = (x * x + y * y).sqrt() * MARGIN;
        (
            GradientProperties::Conic(self.stops.clone()),
            transform.pre_concat(Matrix::from_scale(radius, radius)),
        )
    }
}

pub(super) fn write(
    root: Ref,
    stops: &[Stop],
    use_opacities: bool,
    space: MaybeDeviceColorSpace,
    chunk: &mut Chunk,
    ser: &Serializer,
) {
    let mesh = mesh(stops, use_opacities);
    let components = stops
        .first()
        .map_or(0, |stop| stop_components(stop, use_opacities).len());
    let filtered = ser.filter_stream_content(&mesh);
    let mut shading = chunk.stream(root, filtered.data());
    filtered.write_filters(&mut shading);
    shading.pair(Name(b"ShadingType"), 6);
    space.write(shading.insert(Name(b"ColorSpace")));
    shading.pair(Name(b"BitsPerCoordinate"), 16);
    shading.pair(Name(b"BitsPerComponent"), 16);
    shading.pair(Name(b"BitsPerFlag"), 8);
    let decode = [COORDINATES, COORDINATES]
        .into_iter()
        .chain(std::iter::repeat_n(COMPONENTS, components))
        .flatten();
    shading.insert(Name(b"Decode")).array().items(decode);
    shading.finish();
}

/// The sectors from each stop to the next one.
fn mesh(stops: &[Stop], use_opacities: bool) -> Vec<u8> {
    let stops = padded_stops(stops);
    let mut mesh = Vec::new();
    for pair in stops.windows(2) {
        let [from, to] = pair else { continue };
        let start = f64::from(from.offset.get()) * 360.0;
        let sweep = f64::from(to.offset.get()) * 360.0 - start;
        if sweep <= 0.0 {
            continue;
        }
        let first = stop_components(from, use_opacities);
        let last = stop_components(to, use_opacities);
        let color = |share: f64| {
            first
                .iter()
                .zip(&last)
                .flat_map(move |(first, last)| {
                    quantize(
                        f64::from(*first) * (1.0 - share) + f64::from(*last) * share,
                        COMPONENTS,
                    )
                })
                .collect::<Vec<_>>()
        };
        let sectors = (sweep / MAX_SECTOR).ceil();
        for index in 0..sectors as u32 {
            let shares = [index, index + 1].map(|index| f64::from(index) / sectors);
            let [start, end] = shares.map(|share| start + sweep * share);
            // No shared edge with the patch before.
            mesh.push(0);
            let points = sector(start, end);
            mesh.extend(
                points
                    .iter()
                    .flatten()
                    .flat_map(|value| quantize(*value, COORDINATES)),
            );
            // Of the corners in the centre, at both ends of the curve, and in the centre.
            let [start, end] = shares.map(color);
            for color in [&start, &start, &end, &end] {
                mesh.extend(color);
            }
        }
    }
    mesh
}

/// The control points of the sector between two angles in degrees.
fn sector(start: f64, end: f64) -> [[f64; 2]; 12] {
    let [from, to] = [start, end].map(|angle| {
        let (sin, cos) = sin_cos_degrees(angle);
        [cos, sin]
    });
    let reach = tan_degrees((end - start) / 4.0).unwrap_or(0.0) * 4.0 / 3.0;
    let center = [0.0; 2];
    let along = |[x, y]: [f64; 2], share: f64| [x * share, y * share];
    [
        center,
        along(from, 1.0 / 3.0),
        along(from, 2.0 / 3.0),
        from,
        [from[0] - reach * from[1], from[1] + reach * from[0]],
        [to[0] + reach * to[1], to[1] - reach * to[0]],
        to,
        along(to, 2.0 / 3.0),
        along(to, 1.0 / 3.0),
        center,
        center,
        center,
    ]
}

/// `value` as a fraction of `range` in 16 bits.
fn quantize(value: f64, [low, high]: [f32; 2]) -> [u8; 2] {
    let share = (value - f64::from(low)) / f64::from(high - low);
    ((share.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16).to_be_bytes()
}
