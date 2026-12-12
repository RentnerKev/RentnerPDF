//! Tiling patterns and shading patterns.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::geometry::matrix::Matrix;
use crate::pdf::num::NormalizedF32;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::shading::{GradientProperties, ShadingFunction};
use crate::pdf::stream::{Stream, StreamBuilder};
use crate::pdf::writer::types::{PaintType, TilingType};
use crate::pdf::writer::{Finish, Name, Ref};

/// A tiling pattern whose tile is `stream`, repeated every `width` by `height` units.
#[derive(Debug, PartialEq)]
pub(crate) struct TilingPattern {
    stream: Stream,
    transform: Matrix,
    width: f32,
    height: f32,
}

impl Eq for TilingPattern {}

impl Hash for TilingPattern {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.stream.hash(state);
        self.transform.hash(state);
        self.width.to_bits().hash(state);
        self.height.to_bits().hash(state);
    }
}

impl TilingPattern {
    pub(crate) fn new(
        stream: Stream,
        transform: Matrix,
        base_opacity: NormalizedF32,
        width: f32,
        height: f32,
        ser: &mut Serializer,
    ) -> Self {
        // Viewers disagree on opacity applied to patterns, so the opacity is part of the tile.
        let stream = if base_opacity == NormalizedF32::ONE {
            stream
        } else {
            let mut builder = StreamBuilder::new(ser, Matrix::IDENTITY);
            let mut surface = builder.surface();
            surface.draw_opacified_stream(base_opacity, stream);
            surface.finish();
            builder.finish()
        };
        Self {
            stream,
            transform,
            width,
            height,
        }
    }
}

impl Cacheable for TilingPattern {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        for error in &self.stream.validation_errors {
            ser.register_validation_error(error.clone());
        }
        let mut chunk = ser.new_chunk();
        let filtered = ser.filter_stream_content(&self.stream.content);
        let mut pattern = chunk.tiling_pattern(root, filtered.data());
        filtered.write_filters(&mut pattern);
        self.stream.resources.write_to(&mut pattern, ser);
        let bbox = crate::pdf::writer::Rect::new(0.0, 0.0, self.width, self.height);
        pattern
            .tiling_type(TilingType::ConstantSpacing)
            .paint_type(PaintType::Colored)
            .bbox(bbox)
            .matrix(self.transform.pdf())
            .x_step(bbox.x2 - bbox.x1)
            .y_step(bbox.y2 - bbox.y1);
        pattern.finish();
        ser.chunk(Section::PatternStreams).extend(&chunk);
    }
}

#[derive(Debug, PartialEq)]
struct ShadingRepr {
    shading: ShadingFunction,
    transform: Matrix,
}

impl Eq for ShadingRepr {}

impl Hash for ShadingRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.shading.hash(state);
        self.transform.hash(state);
    }
}

/// A shading pattern: a shading with the matrix that maps its space to the page.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub(crate) struct ShadingPattern(Arc<ShadingRepr>);

impl ShadingPattern {
    pub(crate) fn new(properties: GradientProperties, transform: Matrix) -> Self {
        Self(Arc::new(ShadingRepr {
            shading: ShadingFunction::new(properties, false),
            transform,
        }))
    }
}

impl Cacheable for ShadingPattern {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let shading = ser.register(self.0.shading.clone());
        let mut pattern = ser.chunk(Section::Patterns).shading_pattern(root);
        pattern.pair(Name(b"Shading"), shading);
        pattern.matrix(self.0.transform.pdf());
        pattern.finish();
    }
}
