use super::{BlendMode, paint_pixel, paint_row};

#[test]
fn a_row_has_the_same_values_as_its_pixels() {
    let coverage: Vec<u8> = (0..=255).collect();
    let shades: Vec<u8> = (0..=255).step_by(15).chain([1, 127, 128, 254]).collect();
    for &below in &shades {
        for &above in &shades {
            for opacity in [0, 1, 128, 255] {
                for alpha in [0, 77, 255] {
                    for mode in [BlendMode::Normal, BlendMode::Multiply] {
                        let color = [above, 255 - above, above / 2, opacity];
                        let before = [below, below / 3, 255 - below, alpha];
                        let mut row = vec![before; coverage.len()];
                        let mut pixels = row.clone();
                        paint_row(&mut row, color, &coverage, mode);
                        for (pixel, &coverage) in pixels.iter_mut().zip(&coverage) {
                            paint_pixel(pixel, color, coverage, mode);
                        }
                        assert_eq!(row, pixels, "{color:?} over {before:?}");
                    }
                }
            }
        }
    }
}
