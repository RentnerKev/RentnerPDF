use super::ToRgb;
use super::icc::{DEFAULT_LAB_RANGE, LabTransform};
use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::dict::keys::{RANGE, WHITE_POINT};

#[derive(Debug, Clone)]
pub(crate) struct Lab {
    transform: LabTransform,
}

impl Lab {
    /// `/BlackPoint` is ignored: like the ICC conversions, `/Lab` has no black point
    /// compensation.
    pub(super) fn new(dict: &Dict<'_>) -> Option<Self> {
        // `/WhitePoint` is required; without it, assume the D50 white of the ICC PCS.
        let white_point = dict
            .get::<[f32; 3]>(WHITE_POINT)
            .unwrap_or([0.9642, 1.0, 0.8249]);
        let range = dict.get::<[f32; 4]>(RANGE).unwrap_or(DEFAULT_LAB_RANGE);

        Some(Self {
            transform: LabTransform::new(white_point, range),
        })
    }

    /// The valid range of a* and b*, `[a_min a_max b_min b_max]`, sanitised.
    pub(super) fn range(&self) -> [f32; 4] {
        self.transform.range()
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

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests;
