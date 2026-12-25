use super::*;

#[test]
fn segment_memory_is_released() {
    let mut budget = MemoryBudget::new(100);
    budget.charge(60).unwrap();
    assert!(budget.charge(60).is_err());
    budget.end_segment();
    budget.charge(60).unwrap();
}

#[test]
fn retained_memory_is_kept() {
    let mut budget = MemoryBudget::new(100);
    budget.charge(60).unwrap();
    budget.retain(60);
    budget.end_segment();
    assert!(budget.charge(60).is_err());
    budget.charge(40).unwrap();
}

#[test]
fn arrays_are_charged_by_their_size() {
    let mut budget = MemoryBudget::new(100);
    budget.charge_array::<u32>(25).unwrap();
    assert!(budget.charge_array::<u8>(1).is_err());
    budget.end_segment();
    assert_eq!(
        budget.charge_array::<u64>(usize::MAX),
        Err(DecodeError::MemoryLimitExceeded)
    );
}

#[test]
fn released_memory_can_be_charged_again() {
    let mut budget = MemoryBudget::new(100);
    budget.charge(60).unwrap();
    budget.release(60);
    budget.charge(60).unwrap();
}
