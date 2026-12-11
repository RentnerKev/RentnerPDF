use super::ToRgb;
use super::icc::LabTransform;
use crate::syntax::object::Dict;
use crate::syntax::object::dict::keys::{BLACK_POINT, RANGE, WHITE_POINT};

#[derive(Debug, Clone)]
pub(crate) struct Lab {
    pub(super) range: [f32; 4],
    transform: LabTransform,
}

impl Lab {
    pub(super) fn new(dict: &Dict<'_>) -> Option<Self> {
        // `/WhitePoint` is required; without it, assume the D50 white of the ICC PCS.
        let white_point = dict
            .get::<[f32; 3]>(WHITE_POINT)
            .unwrap_or([0.9642, 1.0, 0.8249]);
        // Not sure how this should be used.
        let _black_point = dict.get::<[f32; 3]>(BLACK_POINT).unwrap_or([0.0, 0.0, 0.0]);
        let range = dict
            .get::<[f32; 4]>(RANGE)
            .unwrap_or([-100.0, 100.0, -100.0, 100.0]);

        Some(Self {
            range,
            transform: LabTransform::new(white_point),
        })
    }
}

impl ToRgb for Lab {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.transform.convert(input, output)
    }

    fn convert_in_place(&self, input: &mut [u8]) -> Option<()> {
        self.transform.convert_in_place(input)
    }
}
