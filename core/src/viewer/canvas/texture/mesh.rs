//! Mesh shadings, rasterized as triangles with interpolated colors.

use crate::geometry::{Affine, Point};
use crate::interpreter::pattern::ShadingPattern;
use crate::interpreter::shading::{ShadingFunction, ShadingType, Triangle, TriangleVertex};
use crate::number::clamp;
use crate::viewer::Error;
use crate::viewer::canvas::{Canvas, Layer, PixelRect};
use crate::viewer::raster::Budget;

use super::rgba8;

/// The largest number of color components that a shading can have.
const MAX_COMPONENTS: usize = 32;
/// The work to map one patch onto its triangles.
const PATCH_WORK: usize = 1 << 14;
/// How far a pixel center may lie outside a triangle, so that neighbors leave no gap.
const TOLERANCE: f64 = 1.0e-6;

impl Canvas<'_> {
    /// Rasterize a mesh shading. Later triangles cover earlier ones.
    pub(super) fn mesh(
        &mut self,
        pattern: &ShadingPattern,
        bounds: PixelRect,
    ) -> Result<Layer, Error> {
        let mut layer = self.layer(bounds, rgba8(pattern.background()), true)?;
        let (function, patches) = match pattern.shading.shading_type.as_ref() {
            ShadingType::TriangleMesh {
                triangles,
                function,
            } => {
                let mut mesh = Mesh::new(pattern, function.as_ref(), &mut layer, &mut self.budget);
                for triangle in triangles {
                    mesh.fill(triangle)?;
                }
                return Ok(layer);
            }
            ShadingType::CoonsPatchMesh { patches, function } => {
                (function, Patches::Coons(patches.as_slice()))
            }
            ShadingType::TensorProductPatchMesh { patches, function } => {
                (function, Patches::Tensor(patches.as_slice()))
            }
            ShadingType::FunctionBased { .. }
            | ShadingType::RadialAxial { .. }
            | ShadingType::Dummy => return Ok(layer),
        };
        let mut mesh = Mesh::new(pattern, function.as_ref(), &mut layer, &mut self.budget);
        let mut triangles = Vec::new();
        for index in 0..patches.len() {
            mesh.budget.charge(PATCH_WORK)?;
            triangles.clear();
            patches.triangles(index, &mut triangles);
            for triangle in &triangles {
                mesh.fill(triangle)?;
            }
        }
        Ok(layer)
    }
}

enum Patches<'a> {
    Coons(&'a [crate::interpreter::shading::CoonsPatch]),
    Tensor(&'a [crate::interpreter::shading::TensorProductPatch]),
}

impl Patches<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Coons(patches) => patches.len(),
            Self::Tensor(patches) => patches.len(),
        }
    }

    fn triangles(&self, index: usize, buffer: &mut Vec<Triangle>) {
        match self {
            Self::Coons(patches) => patches[index].to_triangles(buffer),
            Self::Tensor(patches) => patches[index].to_triangles(buffer),
        }
    }
}

struct Mesh<'a, 'b> {
    pattern: &'a ShadingPattern,
    function: Option<&'a ShadingFunction>,
    transform: Affine,
    pixel_work: usize,
    layer: &'a mut Layer,
    budget: &'a mut Budget<'b>,
}

impl<'a, 'b> Mesh<'a, 'b> {
    fn new(
        pattern: &'a ShadingPattern,
        function: Option<&'a ShadingFunction>,
        layer: &'a mut Layer,
        budget: &'a mut Budget<'b>,
    ) -> Self {
        let pixel_work = function
            .map_or(0, ShadingFunction::work)
            .saturating_add(pattern.shading.color_space.work())
            .saturating_add(8);
        Self {
            pattern,
            function,
            transform: pattern.matrix,
            pixel_work,
            layer,
            budget,
        }
    }

    fn fill(&mut self, triangle: &Triangle) -> Result<(), Error> {
        self.budget.charge(8)?;
        let vertices = [&triangle.p0, &triangle.p1, &triangle.p2];
        let [a, b, c] = vertices.map(|vertex| self.transform * vertex.point);
        let area = (b - a).cross(c - a);
        if !area.is_finite() || area == 0.0 {
            return Ok(());
        }
        let bbox = self.layer.bbox;
        let top = a.y.min(b.y).min(c.y);
        let bottom = a.y.max(b.y).max(c.y);
        for y in centers(top, bottom, bbox.y_range()) {
            let center = y as f64 + 0.5;
            let Some((left, right)) = span([(a, b), (b, c), (c, a)], center) else {
                continue;
            };
            let columns = centers(left, right, bbox.x_range());
            self.budget
                .charge(1 + columns.len().saturating_mul(self.pixel_work))?;
            for x in columns {
                let point = Point::new(x as f64 + 0.5, center);
                // The weight of a vertex is the area of the triangle opposite to it.
                let first = ((b - point).cross(c - point) / area).clamp(0.0, 1.0);
                let second = clamp((c - point).cross(a - point) / area, 0.0, 1.0 - first);
                let weights = [first, second, 1.0 - first - second].map(|weight| weight as f32);
                if let Some(color) = self.color(vertices, weights) {
                    *self.layer.pixel_mut(x, y) = color;
                }
            }
        }
        Ok(())
    }

    fn color(&self, vertices: [&TriangleVertex; 3], weights: [f32; 3]) -> Option<[u8; 4]> {
        let mut components = [0.0; MAX_COMPONENTS];
        let count = vertices[0].colors.len().min(MAX_COMPONENTS);
        for (vertex, weight) in vertices.into_iter().zip(weights) {
            for (component, color) in components[..count].iter_mut().zip(&vertex.colors) {
                *component += color * weight;
            }
        }
        self.pattern
            .mesh_color(&components[..count], self.function)
            .map(rgba8)
    }
}

/// The pixels of `range` whose centers lie between `start` and `end`.
fn centers(start: f64, end: f64, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    // Casting clamps the values that are too large for a pixel coordinate.
    let first = (start - 0.5 - TOLERANCE).ceil().max(0.0) as usize;
    let last = (end + 0.5 + TOLERANCE).floor().max(0.0) as usize;
    let first = first.clamp(range.start, range.end);
    first..last.clamp(first, range.end)
}

/// Where a horizontal line enters and leaves the triangle with the given edges.
fn span(edges: [(Point, Point); 3], y: f64) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for (from, to) in edges {
        let (top, bottom) = (from.y.min(to.y), from.y.max(to.y));
        if top == bottom || y < top - TOLERANCE || y > bottom + TOLERANCE {
            continue;
        }
        let position = ((y - from.y) / (to.y - from.y)).clamp(0.0, 1.0);
        let x = from.x + position * (to.x - from.x);
        span = Some(span.map_or((x, x), |(left, right)| (left.min(x), right.max(x))));
    }
    span
}
