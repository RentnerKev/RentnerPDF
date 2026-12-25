//! Gradients behind boxes.

use std::f64::consts::TAU;

use super::super::canvas::Ink;
use super::{Error, Painter, rgba};
use crate::display::{Fill, Gradient, GradientKind, GradientPath, Stop};
use crate::geometry::{Affine, Point, Shape};
use crate::interpreter::{BlendMode, FillRule};

/// The number of colors between the first and the last stop.
const STEPS: usize = 1024;
/// The work to find the position of a pixel in a gradient.
const POSITION_WORK: usize = 4;

/// A gradient with its colors in equal steps.
struct GradientInk {
    kind: GradientKind,
    /// From pixels to the unit line or circle of the gradient.
    to_gradient: Affine,
    colors: Vec<[u8; 4]>,
}

impl Ink for GradientInk {
    fn uniform(&self) -> Option<[u8; 4]> {
        None
    }

    fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let Point { x, y } = self.to_gradient * Point::new(x as f64 + 0.5, y as f64 + 0.5);
        let position = match self.kind {
            GradientKind::Linear { .. } => x,
            GradientKind::Radial { .. } => x.hypot(y),
            GradientKind::Conic => (y.atan2(x) / TAU).rem_euclid(1.0),
        };
        let last = self.colors.len().saturating_sub(1);
        // Negative positions become 0.
        let step = (position * last as f64 + 0.5) as usize;
        self.colors.get(step.min(last)).copied().unwrap_or_default()
    }
}

impl Painter<'_> {
    pub(super) fn gradient(&mut self, item: &GradientPath, transform: Affine) -> Result<(), Error> {
        let Some(path) = crate::output::vector_path(&item.path) else {
            return Ok(());
        };
        let to_page = transform * Affine::new(item.gradient.transform.0.map(f64::from));
        let determinant = to_page.determinant();
        if determinant == 0.0 || !determinant.is_finite() {
            return Ok(());
        }
        let area = transform.transform_rect_bbox(path.bounding_box());
        self.canvas.charge_pixels(area, POSITION_WORK)?;
        let ink = GradientInk {
            kind: item.gradient.kind,
            to_gradient: to_page.inverse(),
            colors: colors(&item.gradient),
        };
        self.canvas
            .fill(&path, transform, FillRule::NonZero, ink, BlendMode::Normal)
    }
}

fn colors(gradient: &Gradient) -> Vec<[u8; 4]> {
    let last = (STEPS - 1) as f32;
    let mut stops = gradient.stops.windows(2).peekable();
    (0..STEPS)
        .map(|step| {
            let position = step as f32 / last;
            // Of several stops at one place, the last one counts.
            while stops.next_if(|pair| is_before(pair, position)).is_some() {}
            let color = match stops.peek() {
                Some([from, to]) => mix(from, to, position),
                _ => gradient.stops.last().map(fill),
            };
            color.map_or([0; 4], rgba)
        })
        .collect()
}

fn is_before(pair: &[Stop], position: f32) -> bool {
    pair.last().is_some_and(|stop| stop.offset <= position)
}

fn mix(from: &Stop, to: &Stop, position: f32) -> Option<Fill> {
    let share = ((position - from.offset) / (to.offset - from.offset)).clamp(0.0, 1.0);
    let [start, end] = [fill(from), fill(to)];
    let channel = |start: f32, end: f32| start + (end - start) * share;
    Some(Fill {
        r: channel(start.r, end.r),
        g: channel(start.g, end.g),
        b: channel(start.b, end.b),
        opacity: channel(start.opacity, end.opacity),
    })
}

fn fill(stop: &Stop) -> Fill {
    let [r, g, b] = stop.color;
    Fill {
        r,
        g,
        b,
        opacity: stop.opacity,
    }
}
