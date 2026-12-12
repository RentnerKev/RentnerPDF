crate::flags! {
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    struct Sample: u32 {
        const A = 1;
        const B = 1 << 1;
        const AB = 0b11;
        const HIGH = 1 << 31;
    }
}

#[test]
fn sets_follow_the_bits() {
    assert_eq!(Sample::empty().bits(), 0);
    assert_eq!(Sample::default(), Sample::empty());
    assert_eq!(Sample::all().bits(), 0b11 | 1 << 31);
    assert_eq!(Sample::from_bits_truncate(0xff).bits(), 0b11);
    assert!(Sample::empty().is_empty());
    assert!(Sample::AB.contains(Sample::A));
    assert!(Sample::AB.contains(Sample::empty()));
    assert!(!Sample::A.contains(Sample::AB));

    let mut flags = Sample::A;
    flags |= Sample::HIGH;
    assert_eq!(flags, Sample::A | Sample::HIGH);
    flags.set(Sample::B, true);
    assert!(flags.contains(Sample::AB));
    flags.set(Sample::A, false);
    assert_eq!(flags, Sample::B | Sample::HIGH);
    flags.remove(Sample::HIGH);
    flags.insert(Sample::A);
    assert_eq!(flags & Sample::B, Sample::B);
    flags &= Sample::A;
    assert_eq!(flags, Sample::A);
}

#[test]
fn debug_names_flags_like_bitflags() {
    assert_eq!(format!("{:?}", Sample::empty()), "Sample(0x0)");
    assert_eq!(format!("{:?}", Sample::A), "Sample(A)");
    // A multi-bit flag whose bits earlier flags cover is not listed again.
    assert_eq!(format!("{:?}", Sample::AB), "Sample(A | B)");
    assert_eq!(
        format!("{:?}", Sample::B | Sample::HIGH),
        "Sample(B | HIGH)"
    );
    assert_eq!(format!("{:?}", Sample(0b1001)), "Sample(A | 0x8)");
    assert_eq!(format!("{:?}", Sample(0b1000)), "Sample(0x8)");
}
