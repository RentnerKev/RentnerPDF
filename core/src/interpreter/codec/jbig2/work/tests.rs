use super::*;
use crate::interpreter::codec::jbig2::memory::MemoryBudget;

const TOO_MANY_INSTANCES: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstances);
const TOO_MANY_PIXELS: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstancePixels);

#[test]
fn instances_are_paid_by_coded_data() {
    let mut instances = InstanceAllowance::for_data(&[0; 2]);
    instances.take(40).unwrap();
    instances.take(24).unwrap();
    assert_eq!(instances.take(1), Err(TOO_MANY_INSTANCES));
}

#[test]
fn a_failed_take_keeps_the_allowance() {
    let mut instances = InstanceAllowance::for_data(&[0; 1]);
    assert_eq!(instances.take(u32::MAX), Err(TOO_MANY_INSTANCES));
    instances.take(32).unwrap();
}

#[test]
fn empty_data_places_no_instances() {
    let mut instances = InstanceAllowance::for_data(&[]);
    instances.take(0).unwrap();
    assert_eq!(instances.take(1), Err(TOO_MANY_INSTANCES));
}

#[test]
fn pixels_are_paid_by_the_region() {
    let mut pixels = PixelAllowance::for_region(4, 2, SymbolError::TooManyInstancePixels);
    pixels.take(8, 15).unwrap();
    pixels.take(4, 2).unwrap();
    assert_eq!(pixels.take(1, 1), Err(TOO_MANY_PIXELS));
    pixels.take(0, 100).unwrap();
}

#[test]
fn the_largest_region_does_not_overflow() {
    let mut pixels =
        PixelAllowance::for_region(u32::MAX, u32::MAX, SymbolError::TooManyInstancePixels);
    pixels.take(u32::MAX, u32::MAX).unwrap();
}

#[test]
fn only_visible_pixels_are_drawn() {
    let region = Bitmap::new(10, 5, &mut MemoryBudget::new(usize::MAX)).unwrap();
    assert_eq!(visible_size(&region, 0, 0, 4, 4), (4, 4));
    assert_eq!(visible_size(&region, 8, 3, 4, 4), (2, 2));
    assert_eq!(visible_size(&region, -2, -3, 4, 4), (2, 1));
    assert_eq!(visible_size(&region, 10, 5, 4, 4), (0, 0));
    assert_eq!(visible_size(&region, -4, 0, 4, 4), (0, 4));
    let (far, near) = (i32::MAX.into(), i32::MIN.into());
    assert_eq!(visible_size(&region, far, near, u32::MAX, u32::MAX), (0, 5));
    assert_eq!(
        visible_size(&region, i64::MAX, i64::MIN, u32::MAX, u32::MAX),
        (0, 0)
    );
}
