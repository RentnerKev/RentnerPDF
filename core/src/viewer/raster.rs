//! Scan-convert closed paths with four vertical samples per pixel and
//! integrate horizontal coverage between each pair of edges.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::geometry::{Affine, BezPath, CubicBez, ParamCurve, PathEl, Point, QuadBez};
use crate::interpreter::FillRule;

use crate::viewer::Error;

const SAMPLES: usize = 4;
const MAX_CURVE_SEGMENTS: usize = 4096;
pub(super) const MAX_EDGES: usize = 1 << 18;
const MAX_RASTER_WORK: usize = 1 << 28;

pub(super) struct Budget<'a> {
    remaining: usize,
    cancel: Option<&'a AtomicBool>,
}

impl<'a> Budget<'a> {
    pub(super) fn new(cancel: Option<&'a AtomicBool>) -> Self {
        Self {
            remaining: MAX_RASTER_WORK,
            cancel,
        }
    }

    pub(super) fn remaining(&self) -> usize {
        self.remaining
    }

    pub(super) fn charge(&mut self, work: usize) -> Result<(), Error> {
        self.check_cancel()?;
        self.remaining = self.remaining.checked_sub(work).ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn check_cancel(&self) -> Result<(), Error> {
        if self.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(super) fn cancel(&self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    pub(super) fn is_cancelled(&self) -> bool {
        self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

#[derive(Default)]
pub(super) struct Scratch {
    edges: Vec<Edge>,
    active: Vec<Edge>,
    crossings: Vec<(f64, i32)>,
    coverage: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Edge {
    top_x: f64,
    top_y: f64,
    bottom_y: f64,
    dx_dy: f64,
    winding: i32,
}

pub(super) fn fill(
    path: &BezPath,
    transform: Affine,
    rule: FillRule,
    bounds: (std::ops::Range<usize>, std::ops::Range<usize>),
    scratch: &mut Scratch,
    budget: &mut Budget<'_>,
    mut write: impl FnMut(usize, usize, u8),
) -> Result<(), Error> {
    let (clip_x, clip_y) = bounds;
    if clip_x.is_empty() || clip_y.is_empty() {
        return Ok(());
    }
    let y_clip = (clip_y.start as f64, clip_y.end as f64);
    let (min_x, max_x, min_y, max_y) = edges(path, transform, y_clip, &mut scratch.edges, budget)?;
    if scratch.edges.is_empty() {
        return Ok(());
    }
    let x_start = (min_x.floor() as usize).clamp(clip_x.start, clip_x.end);
    let x_end = (max_x.ceil() as usize).clamp(clip_x.start, clip_x.end);
    let y_start = (min_y.floor() as usize).clamp(clip_y.start, clip_y.end);
    let y_end = (max_y.ceil() as usize).clamp(clip_y.start, clip_y.end);
    if x_start >= x_end || y_start >= y_end {
        return Ok(());
    }
    scratch
        .edges
        .sort_unstable_by(|a, b| a.top_y.total_cmp(&b.top_y));
    let x_len = x_end - x_start;
    if scratch.coverage.len() < x_len {
        scratch.coverage.resize(x_len, 0.0);
    }
    let coverage = &mut scratch.coverage[..x_len];
    let active = &mut scratch.active;
    active.clear();
    let crossings = &mut scratch.crossings;
    let edges_slice = &scratch.edges;
    let mut next_edge = 0usize;
    let x_start_f = x_start as f64;
    let x_end_f = x_end as f64;
    let sample_step = 1.0 / SAMPLES as f64;
    let alpha_scale = 255.0 / SAMPLES as f64;

    for y in y_start..y_end {
        budget.check_cancel()?;
        let row_top = y as f64;
        let row_bottom = (y + 1) as f64;
        while next_edge < edges_slice.len() && edges_slice[next_edge].top_y < row_bottom {
            let edge = edges_slice[next_edge];
            if edge.bottom_y > row_top {
                active.push(edge);
            }
            next_edge += 1;
        }
        active.retain(|edge| edge.bottom_y > row_top);
        if active.is_empty() {
            continue;
        }
        let row_work = active
            .len()
            .saturating_mul(SAMPLES)
            .saturating_add(x_len.saturating_mul(2 * SAMPLES));
        budget.charge(row_work)?;
        coverage.fill(0.0);
        for sample in 0..SAMPLES {
            let scan = row_top + (sample as f64 + 0.5) * sample_step;
            crossings.clear();
            for edge in active.iter() {
                if edge.top_y <= scan && scan < edge.bottom_y {
                    let x = edge.top_x + (scan - edge.top_y) * edge.dx_dy;
                    crossings.push((x, edge.winding));
                }
            }
            if crossings.len() < 2 {
                continue;
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0i32;
            let mut previous = 0.0_f64;
            for &(x, step) in crossings.iter() {
                let inside = match rule {
                    FillRule::NonZero => winding != 0,
                    FillRule::EvenOdd => winding & 1 != 0,
                };
                if inside {
                    let start = previous.max(x_start_f);
                    let end = x.min(x_end_f);
                    if start < end {
                        let first = start.floor() as usize;
                        let last = end.ceil() as usize;
                        if first + 1 == last {
                            coverage[first - x_start] += end - start;
                        } else {
                            coverage[first - x_start] += (first as f64 + 1.0) - start;
                            let mid_start = first + 1 - x_start;
                            let mid_end = last - 1 - x_start;
                            for cell in &mut coverage[mid_start..mid_end] {
                                *cell += 1.0;
                            }
                            coverage[last - 1 - x_start] += end - (last - 1) as f64;
                        }
                    }
                }
                winding += step;
                previous = x;
            }
        }
        for (offset, &covered) in coverage.iter().enumerate() {
            if covered == 0.0 {
                continue;
            }
            let alpha = if covered >= SAMPLES as f64 {
                255
            } else {
                (covered * alpha_scale).round() as u8
            };
            if alpha != 0 {
                write(x_start + offset, y, alpha);
            }
        }
    }
    Ok(())
}

fn edges(
    path: &BezPath,
    transform: Affine,
    y_clip: (f64, f64),
    edges: &mut Vec<Edge>,
    budget: &mut Budget<'_>,
) -> Result<(f64, f64, f64, f64), Error> {
    budget.charge(path.elements().len())?;
    edges.clear();
    let mut bounds = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    let mut subpath = None;
    for segment in path.iter().map(|element| transform * element) {
        if !segment.is_finite() {
            return Err(Error::InvalidPdf);
        }
        match segment {
            PathEl::MoveTo(point) => {
                if let Some((first, last)) = subpath.replace((point, point)) {
                    edge(edges, &mut bounds, y_clip, last, first)?;
                }
            }
            _ => {
                let Some((first, last)) = &mut subpath else {
                    return Err(Error::InvalidPdf);
                };
                let previous = *last;
                *last = match segment {
                    PathEl::LineTo(point) => {
                        edge(edges, &mut bounds, y_clip, previous, point)?;
                        point
                    }
                    PathEl::QuadTo(control, point) => {
                        let deviation = second_difference(previous, control, point);
                        flatten(
                            edges,
                            &mut bounds,
                            y_clip,
                            QuadBez::new(previous, control, point),
                            deviation,
                            budget,
                        )?;
                        point
                    }
                    PathEl::CurveTo(a, b, point) => {
                        let deviation =
                            second_difference(previous, a, b).max(second_difference(a, b, point));
                        flatten(
                            edges,
                            &mut bounds,
                            y_clip,
                            CubicBez::new(previous, a, b, point),
                            deviation,
                            budget,
                        )?;
                        point
                    }
                    PathEl::ClosePath => {
                        edge(edges, &mut bounds, y_clip, previous, *first)?;
                        *first
                    }
                    PathEl::MoveTo(_) => return Err(Error::InvalidPdf),
                };
            }
        }
    }
    if let Some((first, last)) = subpath {
        edge(edges, &mut bounds, y_clip, last, first)?;
    }
    Ok(bounds)
}

fn edge(
    edges: &mut Vec<Edge>,
    bounds: &mut (f64, f64, f64, f64),
    y_clip: (f64, f64),
    a: Point,
    b: Point,
) -> Result<(), Error> {
    if a.y == b.y {
        return Ok(());
    }
    let (top, bottom, winding) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
    if bottom.y <= y_clip.0 || top.y >= y_clip.1 {
        return Ok(());
    }
    if edges.len() == MAX_EDGES {
        return Err(Error::Limit);
    }
    let min_x = top.x.min(bottom.x);
    let max_x = top.x.max(bottom.x);
    bounds.0 = bounds.0.min(min_x);
    bounds.1 = bounds.1.max(max_x);
    bounds.2 = bounds.2.min(top.y);
    bounds.3 = bounds.3.max(bottom.y);
    edges.push(Edge {
        top_x: top.x,
        top_y: top.y,
        bottom_y: bottom.y,
        dx_dy: (bottom.x - top.x) / (bottom.y - top.y),
        winding,
    });
    Ok(())
}

// WebAssembly has no hypot instruction, and the software version dominated
// curve flattening. Coordinates are finite here; an overflow to infinity
// still exceeds the segment limit.
fn second_difference(a: Point, b: Point, c: Point) -> f64 {
    let dx = a.x - 2.0 * b.x + c.x;
    let dy = a.y - 2.0 * b.y + c.y;
    (dx * dx + dy * dy).sqrt()
}

fn flatten(
    edges: &mut Vec<Edge>,
    bounds: &mut (f64, f64, f64, f64),
    y_clip: (f64, f64),
    curve: impl ParamCurve,
    deviation: f64,
    budget: &mut Budget<'_>,
) -> Result<(), Error> {
    // The cubic second derivative is at most six times this deviation.
    // For N segments, the chord error is at most 6*deviation/(8*N*N).
    let steps = (6.0 * deviation).sqrt().ceil().max(1.0) as usize;
    if steps > MAX_CURVE_SEGMENTS {
        return Err(Error::Limit);
    }
    budget.charge(steps)?;
    let mut previous = curve.eval(0.0);
    for i in 1..=steps {
        let point = curve.eval(i as f64 / steps as f64);
        if !point.is_finite() {
            return Err(Error::InvalidPdf);
        }
        edge(edges, bounds, y_clip, previous, point)?;
        previous = point;
    }
    Ok(())
}
