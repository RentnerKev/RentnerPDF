//! Shading patterns.

use crate::geometry::{Affine, Point};
use crate::interpreter::encode::{
    EncodedRadialAxialShading, EncodedShadingPattern, EncodedShadingType, RadialAxialParams,
};
use crate::interpreter::pattern::ShadingPattern;
use crate::interpreter::shading::ShadingType;
use crate::viewer::Error;
use crate::viewer::canvas::{Canvas, PixelRect};

use super::{Source, rgba8};

const MIN_STEPS: usize = 256;
const MAX_STEPS: usize = 8192;
/// The work to find the position of a pixel in a gradient or a tile.
pub(super) const POSITION_WORK: usize = 4;

/// An axial or radial shading with its colors in equal steps.
pub(super) struct Gradient {
    shading: EncodedRadialAxialShading,
    to_shading: Affine,
    colors: Vec<[u8; 4]>,
    background: [u8; 4],
}

impl Gradient {
    pub(super) fn color(&self, x: usize, y: usize) -> [u8; 4] {
        let Some(position) = self.shading.position(self.to_shading * pixel_center(x, y)) else {
            return self.background;
        };
        let last = self.colors.len().saturating_sub(1);
        let step = (position * last as f32 + 0.5) as usize;
        self.colors
            .get(step.min(last))
            .copied()
            .unwrap_or(self.background)
    }
}

/// A shading whose function is evaluated for every pixel.
pub(super) struct Sampled(EncodedShadingPattern);

impl Sampled {
    pub(super) fn color(&self, x: usize, y: usize) -> [u8; 4] {
        rgba8(self.0.sample(self.0.base_transform * pixel_center(x, y)))
    }
}

impl Canvas<'_> {
    pub(super) fn shading(
        &mut self,
        pattern: &ShadingPattern,
        bounds: PixelRect,
    ) -> Result<Option<Source>, Error> {
        let determinant = pattern.matrix.determinant();
        if !pattern.matrix.is_finite() || !determinant.is_finite() || determinant == 0.0 {
            return Ok(None);
        }
        let color_work = pattern.shading.color_space.work();
        let function = match pattern.shading.shading_type.as_ref() {
            ShadingType::Dummy => return Ok(None),
            ShadingType::TriangleMesh { .. }
            | ShadingType::CoonsPatchMesh { .. }
            | ShadingType::TensorProductPatchMesh { .. } => {
                let layer = self.mesh(pattern, bounds)?;
                // The colors of the mesh include the opacity.
                return Ok(Some(Source::Raster {
                    layer,
                    opacity: 255,
                }));
            }
            ShadingType::FunctionBased { function, .. }
            | ShadingType::RadialAxial { function, .. } => function,
        };
        let sample_work = function.work().saturating_add(color_work);
        let encoded = pattern.encode();
        if let EncodedShadingType::RadialAxial(shading) = &encoded.shading_type {
            self.budget
                .charge(bounds.pixels().saturating_mul(POSITION_WORK))?;
            let steps = steps(shading, encoded.base_transform);
            if steps < bounds.pixels() {
                self.budget.charge(sample_work.saturating_mul(steps))?;
                let last = (steps - 1) as f32;
                return Ok(Some(Source::Gradient(Gradient {
                    colors: (0..steps)
                        .map(|step| rgba8(shading.sample_t(&encoded, step as f32 / last)))
                        .collect(),
                    background: rgba8(pattern.background()),
                    to_shading: encoded.base_transform,
                    shading: shading.clone(),
                })));
            }
        }
        self.budget
            .charge(bounds.pixels().saturating_mul(sample_work))?;
        Ok(Some(Source::Sampled(Box::new(Sampled(encoded)))))
    }
}

/// The number of colors that gives every pixel along the gradient at least two of them.
fn steps(shading: &EncodedRadialAxialShading, to_shading: Affine) -> usize {
    let [a, _, c, ..] = to_shading.as_coeffs();
    let length = match &shading.params {
        // The shading runs from 0 to 1 along the x axis.
        RadialAxialParams::Axial => 1.0 / a.hypot(c),
        RadialAxialParams::Radial { p1, r } => {
            (p1.x.hypot(p1.y) + (r.y - r.x).abs()) / to_shading.determinant().abs().sqrt()
        }
    };
    ((2.0 * length) as usize).clamp(MIN_STEPS, MAX_STEPS)
}

pub(super) fn pixel_center(x: usize, y: usize) -> Point {
    Point::new(x as f64 + 0.5, y as f64 + 0.5)
}
