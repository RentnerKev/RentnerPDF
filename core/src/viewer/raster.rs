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

    pub(super) fn charge(&mut self, work: usize) -> Result<(), Error> {
        self.check_cancel()?;
        self.remaining = self.remaining.checked_sub(work).ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn check_cancel(&self) -> Result<(), Error> {
        if self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Edge {
    top: Point,
    bottom: Point,
    winding: i32,
}

pub(super) fn fill(
    path: &BezPath,
    transform: Affine,
    rule: FillRule,
    size: (usize, usize),
    budget: &mut Budget<'_>,
    mut write: impl FnMut(usize, u8),
) -> Result<(), Error> {
    let edges = edges(path, transform, budget)?;
    if edges.is_empty() {
        return Ok(());
    }
    let x_range = range(
        edges.iter().flat_map(|edge| [edge.top.x, edge.bottom.x]),
        size.0,
    );
    let y_range = range(
        edges.iter().flat_map(|edge| [edge.top.y, edge.bottom.y]),
        size.1,
    );
    if x_range.is_empty() || y_range.is_empty() {
        return Ok(());
    }
    let edge_tests = edges.len().saturating_mul(SAMPLES);
    let row_work = edge_tests.saturating_add(x_range.len().saturating_mul(2 * SAMPLES));
    budget.charge(row_work.saturating_mul(y_range.len()))?;
    let mut coverage = vec![0.0; x_range.len()];
    let mut crossings = Vec::new();
    for y in y_range {
        budget.check_cancel()?;
        coverage.fill(0.0);
        for sample in 0..SAMPLES {
            let scan = y as f64 + (sample as f64 + 0.5) / SAMPLES as f64;
            crossings.clear();
            for edge in &edges {
                if edge.top.y <= scan && scan < edge.bottom.y {
                    let t = (scan - edge.top.y) / (edge.bottom.y - edge.top.y);
                    let x = edge.top.x * (1.0 - t) + edge.bottom.x * t;
                    crossings.push((x, edge.winding));
                }
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0i32;
            let mut previous = 0.0_f64;
            for &(x, step) in &crossings {
                let inside = match rule {
                    FillRule::NonZero => winding != 0,
                    FillRule::EvenOdd => winding & 1 != 0,
                };
                if inside {
                    let start = previous.max(x_range.start as f64);
                    let end = x.min(x_range.end as f64);
                    if start < end {
                        for column in start.floor() as usize..end.ceil() as usize {
                            let width = end.min(column as f64 + 1.0) - start.max(column as f64);
                            coverage[column - x_range.start] += width;
                        }
                    }
                }
                winding += step;
                previous = x;
            }
        }
        let row = y * size.0 + x_range.start;
        for (index, covered) in coverage.iter().copied().enumerate() {
            let alpha = (covered * (255.0 / SAMPLES as f64)).round() as u8;
            if alpha != 0 {
                write(row + index, alpha);
            }
        }
    }
    Ok(())
}

pub(super) fn range(values: impl Iterator<Item = f64>, limit: usize) -> std::ops::Range<usize> {
    let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), value| {
        (min.min(value), max.max(value))
    });
    (min.floor() as usize).min(limit)..(max.ceil() as usize).min(limit)
}

fn edges(path: &BezPath, transform: Affine, budget: &mut Budget<'_>) -> Result<Vec<Edge>, Error> {
    budget.charge(path.elements().len())?;
    let mut edges = Vec::new();
    let mut subpath = None;
    for segment in path.iter().map(|element| transform * element) {
        if !segment.is_finite() {
            return Err(Error::InvalidPdf);
        }
        match segment {
            PathEl::MoveTo(point) => {
                if let Some((first, last)) = subpath.replace((point, point)) {
                    edge(&mut edges, last, first)?;
                }
            }
            _ => {
                let Some((first, last)) = &mut subpath else {
                    return Err(Error::InvalidPdf);
                };
                let previous = *last;
                *last = match segment {
                    PathEl::LineTo(point) => {
                        edge(&mut edges, previous, point)?;
                        point
                    }
                    PathEl::QuadTo(control, point) => {
                        let deviation = second_difference(previous, control, point);
                        flatten(
                            &mut edges,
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
                            &mut edges,
                            CubicBez::new(previous, a, b, point),
                            deviation,
                            budget,
                        )?;
                        point
                    }
                    PathEl::ClosePath => {
                        edge(&mut edges, previous, *first)?;
                        *first
                    }
                    PathEl::MoveTo(_) => return Err(Error::InvalidPdf),
                };
            }
        }
    }
    if let Some((first, last)) = subpath {
        edge(&mut edges, last, first)?;
    }
    Ok(edges)
}

fn edge(edges: &mut Vec<Edge>, a: Point, b: Point) -> Result<(), Error> {
    if a.y == b.y {
        return Ok(());
    }
    if edges.len() == MAX_EDGES {
        return Err(Error::Limit);
    }
    let (top, bottom, winding) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
    edges.push(Edge {
        top,
        bottom,
        winding,
    });
    Ok(())
}

fn second_difference(a: Point, b: Point, c: Point) -> f64 {
    let dx = a.x - 2.0 * b.x + c.x;
    let dy = a.y - 2.0 * b.y + c.y;
    dx.hypot(dy)
}

fn flatten(
    edges: &mut Vec<Edge>,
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
        edge(edges, previous, point)?;
        previous = point;
    }
    Ok(())
}
