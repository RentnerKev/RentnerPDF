use super::*;

#[test]
fn tile_memory_is_released() {
    let mut budget = MemoryBudget::new(100);
    budget.charge::<u8>(60).unwrap();
    assert!(budget.charge::<u8>(60).is_err());
    budget.end_tile();
    budget.charge::<u8>(60).unwrap();
}

#[test]
fn retained_memory_is_kept() {
    let mut budget = MemoryBudget::new(100);
    budget.retain::<u32>(15).unwrap();
    budget.end_tile();
    assert!(budget.charge::<u8>(41).is_err());
    assert_eq!(budget.remaining::<u8>(), 40);
    assert_eq!(budget.remaining::<u32>(), 10);
    budget.charge::<u8>(40).unwrap();
}

#[test]
fn overflowing_charges_fail() {
    let mut budget = MemoryBudget::new(usize::MAX);
    assert!(budget.charge::<u64>(u64::MAX).is_err());
    budget.retain::<u8>(usize::MAX as u64).unwrap();
    assert!(budget.charge::<u8>(1).is_err());
}
