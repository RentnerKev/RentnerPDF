//! Trigonometry with basic arithmetic only, so native and WebAssembly builds
//! compute the same bits: the platforms' math libraries (`sin`, `cos`,
//! `tan`, `hypot`) may differ in the last place, and the PDF bytes of both
//! backends must match. Square roots are exact on every IEEE 754 platform
//! and need no replacement.

/// Sine and cosine of an angle in degrees, exact at multiples of 90° and
/// within a few units in the last place elsewhere.
pub(crate) fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() {
        return (0.0, 1.0);
    }
    let turn = degrees.rem_euclid(360.0);
    // The nearest multiple of 90° and the rest in `-45..=45`.
    let quadrant = (turn / 90.0).round();
    let rest = turn - quadrant * 90.0;
    let x = rest * (std::f64::consts::PI / 180.0);
    let (sin, cos) = if rest == 0.0 {
        (0.0, 1.0)
    } else {
        (sin_series(x), cos_series(x))
    };
    match quadrant as u8 % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The tangent of an angle in degrees; 90° and 270° have none.
pub(crate) fn tan_degrees(degrees: f64) -> Option<f64> {
    let (sin, cos) = sin_cos_degrees(degrees);
    (cos.abs() > 1e-12).then(|| sin / cos)
}

/// Taylor series for `|x| <= π/4`, to the term below `f64` precision.
fn sin_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..=10_u32 {
        let k = f64::from(2 * n * (2 * n + 1));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

fn cos_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..=10_u32 {
        let k = f64::from((2 * n - 1) * (2 * n));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

#[cfg(test)]
mod tests;
