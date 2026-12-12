use super::ToRgb;
use super::icc::ICCProfile;
use std::sync::LazyLock;

#[derive(Debug, Clone)]
pub(crate) struct DeviceCmyk;

impl ToRgb for DeviceCmyk {
    fn convert(&self, input: &[u8], output: &mut [u8]) -> Option<()> {
        CMYK_TRANSFORM.as_ref()?.convert(input, output)
    }
}

/// The bundled CMYK profile. It always parses (see the test); without it, conversions
/// would fail like those of other unusable colour spaces instead of panicking.
static CMYK_TRANSFORM: LazyLock<Option<ICCProfile>> = LazyLock::new(|| {
    ICCProfile::new(
        include_bytes!("../../../assets/icc/CGATS001Compat-v2-micro.icc"),
        4,
    )
});

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_profile_parses() {
        assert!(CMYK_TRANSFORM.is_some());
        let mut output = [0; 3];
        DeviceCmyk
            .convert(&[0, 0, 0, 0], &mut output)
            .expect("converts");
        assert!(output.iter().all(|value| *value > 200), "{output:?}");
    }
}
