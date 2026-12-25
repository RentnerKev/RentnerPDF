use super::*;

#[test]
fn row_values_combine_the_bitplanes() {
    let budget = &mut MemoryBudget::new(usize::MAX);
    let mut low = Bitmap::new(40, 2, budget).unwrap();
    let mut high = Bitmap::new(40, 2, budget).unwrap();
    low.set_pixel(1, 1, 1);
    low.set_pixel(39, 1, 1);
    high.set_pixel(1, 1, 1);
    high.set_pixel(33, 1, 1);

    let image = GrayScaleImage {
        width: 40,
        planes: vec![low, high],
    };
    let mut row = vec![7; 40];
    image.row_values(1, &mut row);

    let mut expected = vec![0; 40];
    expected[1] = 3;
    expected[33] = 2;
    expected[39] = 1;
    assert_eq!(row, expected);
}
