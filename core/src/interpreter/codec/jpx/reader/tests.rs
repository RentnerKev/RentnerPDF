use super::*;

#[test]
fn reads_of_more_than_32_bits_fail() {
    let data = [0x12; 8];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read_bits_with_stuffing(33), None);
    assert_eq!(reader.read_bits_with_stuffing(32), Some(0x1212_1212));
}

#[test]
fn a_stuffing_check_at_the_end_does_not_panic() {
    let mut reader = BitReader::new(&[0xff]);
    assert_eq!(reader.read_bits_with_stuffing(7), Some(0x7f));
    assert!(reader.needs_to_read_stuff_bit());
    assert_eq!(reader.read_bits_with_stuffing(2), None);
    reader.jump_to_end();
    assert!(!reader.needs_to_read_stuff_bit());
}
