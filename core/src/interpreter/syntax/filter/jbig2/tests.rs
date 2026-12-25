use super::*;

fn packed(rows: &[u32], stride: usize, width: u32) -> Vec<u8> {
    pack_rows(rows.chunks_exact(stride), width).unwrap()
}

#[test]
fn rows_are_inverted_and_padded() {
    assert_eq!(
        packed(&[0xF00F_0000, 0x0000_0000], 1, 12),
        [0x0F, 0xF0, 0xFF, 0xF0]
    );
    assert_eq!(packed(&[0x0000_0001], 1, 32), [0xFF, 0xFF, 0xFF, 0xFE]);
}

#[test]
fn rows_end_inside_a_word() {
    let rows = [0xFFFF_FFFF, 0x8000_0000];
    assert_eq!(packed(&rows, 2, 40), [0x00, 0x00, 0x00, 0x00, 0x7F]);
    assert_eq!(packed(&rows, 2, 33), [0x00, 0x00, 0x00, 0x00, 0x00]);
}
