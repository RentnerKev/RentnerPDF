use super::*;

#[test]
fn reproduces_multilinear_functions_exactly() {
    let grid = Grid::<3>::sample(5, |input| [input[0], input[1] * 0.4, 1.0 - input[2]]);
    for pixel in [[0, 0, 0], [255, 255, 255], [17, 128, 200], [254, 1, 77]] {
        let [r, g, b] = pixel.map(f32::from);
        let expected = [r, g * 0.4, 255.0 - b].map(|value| (value + 0.5) as u8);
        assert_eq!(grid.eval(pixel), expected, "{pixel:?}");
    }

    let grid = Grid::<4>::sample(3, |input| {
        [input[0] * input[3], input[1], (input[2] + input[3]) / 2.0]
    });
    for pixel in [
        [0, 0, 0, 0],
        [255, 255, 255, 255],
        [10, 20, 30, 40],
        [200, 3, 128, 255],
    ] {
        let [c, m, y, k] = pixel.map(|value| f32::from(value) / 255.0);
        let expected = [c * k, m, (y + k) / 2.0].map(|value| (value * 255.0 + 0.5) as u8);
        let actual = grid.eval(pixel);
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(
                actual.abs_diff(expected) <= 1,
                "{pixel:?}: {actual} vs {expected}"
            );
        }
    }
}
