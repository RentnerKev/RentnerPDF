use super::*;

#[test]
fn combine_far_away() {
    let budget = &mut MemoryBudget::new(usize::MAX);
    let mut page = Bitmap::new(8, 8, budget).unwrap();
    let region = Bitmap::new_with(8, 8, 0, 0, true, budget).unwrap();
    page.combine(&region, i32::MAX - 1, 0, CombinationOperator::Or);
    page.combine(&region, 0, i32::MAX - 1, CombinationOperator::Or);
    assert!(page.data.iter().all(|&w| w == 0));
}

#[test]
fn combine_operators() {
    let budget = &mut MemoryBudget::new(usize::MAX);
    let mut source = Bitmap::new(2, 1, budget).unwrap();
    source.set_pixel(0, 0, 1);

    let combine = |operator, dest_pixels: [u8; 3]| {
        let mut dest = Bitmap::new(3, 1, &mut MemoryBudget::new(usize::MAX)).unwrap();
        for (x, pixel) in dest_pixels.into_iter().enumerate() {
            dest.set_pixel(x as u32, 0, pixel);
        }

        dest.combine(&source, 1, 0, operator);
        (0..3).map(|x| dest.get_pixel(x, 0)).collect::<Vec<_>>()
    };

    // The source pixels 1 and 0 land on the destination pixels 1 and 2.
    assert_eq!(combine(CombinationOperator::Or, [0, 0, 1]), [0, 1, 1]);
    assert_eq!(combine(CombinationOperator::And, [1, 1, 1]), [1, 1, 0]);
    assert_eq!(combine(CombinationOperator::Xor, [0, 1, 1]), [0, 0, 1]);
    assert_eq!(combine(CombinationOperator::Xnor, [1, 0, 1]), [1, 0, 0]);
    assert_eq!(combine(CombinationOperator::Replace, [1, 0, 1]), [1, 1, 0]);
}
