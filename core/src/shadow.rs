//! Boxes with a Gaussian blur: the shape of soft shadows.
//!
//! The blur of a box is the product of two blurred edges per horizontal
//! slice. The straight part of a box is one slice; corners are cut into
//! slices that are thin compared to the blur.

use crate::geometry::BezPath;

/// Standard deviations of the blur after which an edge has ended.
pub(crate) const REACH: f32 = 3.0;
/// The height of a slice of a corner in standard deviations.
const SLICE: f32 = 0.25;

/// The control points of a quarter circle with the radius 1.
const KAPPA: f64 = 0.552_284_749_830_793_4;

const STEPS_PER_DEVIATION: usize = 32;
const STEPS: usize = REACH as usize * STEPS_PER_DEVIATION + 1;

/// The distribution function of the normal distribution from the mean to
/// [`REACH`], where it is 1.
static NORMAL: [f32; STEPS] = normal_table();

/// The series is computed with basic arithmetic, so that every platform has
/// the same table.
const fn normal_table() -> [f32; STEPS] {
    let mut areas = [0.0_f64; STEPS];
    let mut index = 0;
    while index < STEPS {
        let deviations = index as f64 / STEPS_PER_DEVIATION as f64;
        let mut term = deviations;
        let mut n = 1;
        while n <= 40 {
            areas[index] += term / (2 * n - 1) as f64;
            term *= -deviations * deviations / (2 * n) as f64;
            n += 1;
        }
        index += 1;
    }
    let mut table = [0.0; STEPS];
    index = 0;
    while index < STEPS {
        table[index] = (0.5 + 0.5 * areas[index] / areas[STEPS - 1]) as f32;
        index += 1;
    }
    table
}

/// The share of a blurred edge that is before `deviations`.
fn normal(deviations: f32) -> f32 {
    let position = deviations.abs() * STEPS_PER_DEVIATION as f32;
    let index = position as usize;
    let upper = match NORMAL.get(index..).and_then(<[f32]>::first_chunk) {
        Some([from, to]) => from + (to - from) * (position - index as f32),
        None => 1.0,
    };
    if deviations < 0.0 { 1.0 - upper } else { upper }
}

/// How many deviations from the mean `share` of the distribution ends: the
/// inverse of [`normal`].
pub(crate) fn normal_deviations(share: f32) -> f32 {
    let upper = share.max(1.0 - share);
    let index = NORMAL.partition_point(|value| *value < upper);
    let steps = match NORMAL
        .get(index.saturating_sub(1)..)
        .and_then(<[f32]>::first_chunk)
    {
        Some([from, to]) if index > 0 => index as f32 - 1.0 + (upper - from) / (to - from),
        _ => index as f32,
    };
    let deviations = steps / STEPS_PER_DEVIATION as f32;
    if share < 0.5 { -deviations } else { deviations }
}

/// A blurred box from the origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BlurredBox {
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Corner radii (horizontal, vertical) that fit the sides: top left, top
    /// right, bottom right, bottom left.
    pub(crate) radii: [(f32, f32); 4],
    /// The standard deviation of the blur; positive.
    pub(crate) deviation: f32,
}

/// The blurred box along a horizontal line.
pub(crate) struct BlurredRow {
    slices: Vec<Slice>,
    deviation: f32,
    /// From where to where the row has its highest value.
    plateau: Option<(f32, f32)>,
    highest: f32,
}

/// A slice of the box from `left` to `right`; `share` is what the vertical
/// blur leaves of it.
struct Slice {
    left: f32,
    right: f32,
    share: f32,
}

impl BlurredBox {
    /// How far the blur reaches out of the box.
    pub(crate) fn reach(&self) -> f32 {
        REACH * self.deviation
    }

    /// The edge of the box moved outwards by `distance`.
    pub(crate) fn outline(&self, distance: f64) -> BezPath {
        let (right, bottom) = (f64::from(self.width), f64::from(self.height));
        let [top_left, top_right, bottom_right, bottom_left] =
            self.radii.map(|(x, y)| (f64::from(x), f64::from(y)));
        // The way into the corner and the way out of it, clockwise.
        let corners = [
            (
                (0.0, top_left.1),
                (0.0, -1.0),
                (top_left.0, 0.0),
                (1.0, 0.0),
            ),
            (
                (right - top_right.0, 0.0),
                (1.0, 0.0),
                (right, top_right.1),
                (0.0, 1.0),
            ),
            (
                (right, bottom - bottom_right.1),
                (0.0, 1.0),
                (right - bottom_right.0, bottom),
                (-1.0, 0.0),
            ),
            (
                (bottom_left.0, bottom),
                (-1.0, 0.0),
                (0.0, bottom - bottom_left.1),
                (0.0, -1.0),
            ),
        ];
        let mut path = BezPath::new();
        for (index, (start, inwards, end, outwards)) in corners.into_iter().enumerate() {
            // Outside is on the left of a clockwise direction.
            let start = (
                start.0 + inwards.1 * distance,
                start.1 - inwards.0 * distance,
            );
            let end = (end.0 + outwards.1 * distance, end.1 - outwards.0 * distance);
            let width = (end.0 - start.0).abs();
            let height = (end.1 - start.1).abs();
            if index == 0 {
                path.move_to(start);
            } else {
                path.line_to(start);
            }
            let control = |point: (f64, f64), direction: (f64, f64), sign: f64| {
                (
                    point.0 + direction.0 * width * KAPPA * sign,
                    point.1 + direction.1 * height * KAPPA * sign,
                )
            };
            path.curve_to(
                control(start, inwards, 1.0),
                control(end, outwards, -1.0),
                end,
            );
        }
        path.close_path();
        path
    }

    /// The left and the right edge at `y`.
    fn edges(&self, y: f32) -> (f32, f32) {
        let [top_left, top_right, bottom_right, bottom_left] = self.radii;
        let from_bottom = self.height - y;
        let inset = |top, bottom| f32::max(corner_inset(top, y), corner_inset(bottom, from_bottom));
        (
            inset(top_left, bottom_left),
            self.width - inset(top_right, bottom_right),
        )
    }

    pub(crate) fn row(&self, y: f32) -> BlurredRow {
        let [top_left, top_right, bottom_right, bottom_left] = self.radii;
        // The straight part, which is empty where round corners overlap.
        let start = top_left.1.max(top_right.1).min(self.height);
        let end = (self.height - bottom_left.1.max(bottom_right.1)).max(start);
        let mut slices = Vec::new();
        let mut cut = |from: f32, to: f32, height: f32| {
            let from = from.max(y - self.reach());
            let to = to.min(y + self.reach());
            if from >= to {
                return;
            }
            let count = ((to - from) / height).ceil().max(1.0);
            for index in 0..count as u32 {
                let edge = |index: u32| from + (to - from) * (index as f32 / count);
                let (from, to) = (edge(index), edge(index + 1));
                let (left, right) = self.edges((from + to) / 2.0);
                let share = normal((to - y) / self.deviation) - normal((from - y) / self.deviation);
                slices.push(Slice { left, right, share });
            }
        };
        let thin = SLICE * self.deviation;
        cut(0.0, start, thin);
        cut(start, end, f32::INFINITY);
        cut(end, self.height, thin);
        BlurredRow::new(slices, self.deviation)
    }
}

/// How far a rounded corner is inside of the box, `y` below its edge.
fn corner_inset((width, height): (f32, f32), y: f32) -> f32 {
    if y >= height {
        return 0.0;
    }
    let rise = (1.0 - y / height).min(1.0);
    width * (1.0 - (1.0 - rise * rise).sqrt())
}

impl BlurredRow {
    fn new(slices: Vec<Slice>, deviation: f32) -> Self {
        let reach = REACH * deviation;
        let left = slices.iter().map(|slice| slice.left).fold(0.0, f32::max);
        let right = slices.iter().map(|slice| slice.right);
        let right = right.fold(f32::INFINITY, f32::min);
        Self {
            highest: slices.iter().map(|slice| slice.share).sum(),
            plateau: (left + reach < right - reach).then_some((left + reach, right - reach)),
            slices,
            deviation,
        }
    }

    /// How much of the shadow is at `x`, from 0 to 1.
    pub(crate) fn at(&self, x: f32) -> f32 {
        if self
            .plateau
            .is_some_and(|(start, end)| (start..end).contains(&x))
        {
            return self.highest;
        }
        let edge = |edge: f32| normal((edge - x) / self.deviation);
        self.slices
            .iter()
            .map(|slice| slice.share * (edge(slice.right) - edge(slice.left)))
            .sum()
    }
}

#[cfg(test)]
mod tests;
