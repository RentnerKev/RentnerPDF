use super::*;

#[test]
fn bit_reader_16() {
    let data = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
    let mut reader = BitReader::new(&data);
    assert_eq!(
        reader.read(16).unwrap() as u16,
        u16::from_be_bytes([0x01, 0x02])
    );
    assert_eq!(
        reader.read(16).unwrap() as u16,
        u16::from_be_bytes([0x03, 0x04])
    );
    assert_eq!(
        reader.read(16).unwrap() as u16,
        u16::from_be_bytes([0x05, 0x06])
    );
}

#[test]
fn bit_writer_16() {
    let mut buf = vec![0_u8; 6];
    let mut writer = BitWriter::new(&mut buf, 16).unwrap();
    writer
        .write(u16::from_be_bytes([0x01, 0x02]) as u32)
        .unwrap();
    writer
        .write(u16::from_be_bytes([0x03, 0x04]) as u32)
        .unwrap();
    writer
        .write(u16::from_be_bytes([0x05, 0x06]) as u32)
        .unwrap();

    assert_eq!(buf, [0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
}

#[test]
fn bit_reader_12() {
    let data = [0b10011000, 0b00011111, 0b10101001, 0b11101001, 0b00011010];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(12).unwrap(), 0b100110000001);
    assert_eq!(reader.read(12).unwrap(), 0b111110101001);
    assert_eq!(reader.read(12).unwrap(), 0b111010010001);
}

#[test]
fn bit_reader_9() {
    let data = [0b10011000, 0b00011111, 0b10101001, 0b11101001, 0b00011010];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(9).unwrap(), 0b100110000);
    assert_eq!(reader.read(9).unwrap(), 0b001111110);
    assert_eq!(reader.read(9).unwrap(), 0b101001111);
    assert_eq!(reader.read(9).unwrap(), 0b010010001);
}

#[test]
fn bit_writer_8() {
    let mut buf = vec![0_u8; 3];
    let mut writer = BitWriter::new(&mut buf, 8).unwrap();
    writer.write(0x01).unwrap();
    writer.write(0x02).unwrap();
    writer.write(0x03).unwrap();

    assert_eq!(buf, [0x01, 0x02, 0x03]);
}

#[test]
fn bit_reader_8() {
    let data = [0x01, 0x02, 0x03];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(8).unwrap(), 0x01);
    assert_eq!(reader.read(8).unwrap(), 0x02);
    assert_eq!(reader.read(8).unwrap(), 0x03);
}

#[test]
fn bit_reader_8_unaligned() {
    let data = [0b1010_1100, 0b0101_0011];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(4).unwrap(), 0b1010);
    assert_eq!(reader.read(8).unwrap(), 0b1100_0101);
    assert_eq!(reader.read(4).unwrap(), 0b0011);

    // 8 bits from bit 1 need the second byte too.
    let mut reader = BitReader::new(&data[..1]);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert!(reader.read(8).is_none());
}

#[test]
fn bit_writer_4() {
    let mut buf = vec![0_u8; 3];
    let mut writer = BitWriter::new(&mut buf, 4).unwrap();
    writer.write(0b1001).unwrap();
    writer.write(0b1000).unwrap();
    writer.write(0b0001).unwrap();
    writer.write(0b1111).unwrap();
    writer.write(0b1010).unwrap();
    writer.write(0b1001).unwrap();

    assert_eq!(buf, [0b10011000, 0b00011111, 0b10101001]);
}

#[test]
fn bit_reader_4() {
    let data = [0b10011000, 0b00011111, 0b10101001];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(4).unwrap(), 0b1001);
    assert_eq!(reader.read(4).unwrap(), 0b1000);
    assert_eq!(reader.read(4).unwrap(), 0b0001);
    assert_eq!(reader.read(4).unwrap(), 0b1111);
    assert_eq!(reader.read(4).unwrap(), 0b1010);
    assert_eq!(reader.read(4).unwrap(), 0b1001);
}

#[test]
fn bit_writer_2() {
    let mut buf = vec![0_u8; 2];
    let mut writer = BitWriter::new(&mut buf, 2).unwrap();
    writer.write(0b10).unwrap();
    writer.write(0b01).unwrap();
    writer.write(0b10).unwrap();
    writer.write(0b00).unwrap();
    writer.write(0b00).unwrap();
    writer.write(0b01).unwrap();
    writer.write(0b00).unwrap();
    writer.write(0b00).unwrap();

    assert_eq!(buf, [0b10011000, 0b00010000]);
}

#[test]
fn bit_reader_2() {
    let data = [0b10011000, 0b00010000];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(2).unwrap(), 0b10);
    assert_eq!(reader.read(2).unwrap(), 0b01);
    assert_eq!(reader.read(2).unwrap(), 0b10);
    assert_eq!(reader.read(2).unwrap(), 0b00);
    assert_eq!(reader.read(2).unwrap(), 0b00);
    assert_eq!(reader.read(2).unwrap(), 0b01);
    assert_eq!(reader.read(2).unwrap(), 0b00);
    assert_eq!(reader.read(2).unwrap(), 0b00);
}

#[test]
fn bit_writer_1() {
    let mut buf = vec![0_u8; 2];
    let mut writer = BitWriter::new(&mut buf, 1).unwrap();
    writer.write(0b1).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b1).unwrap();
    writer.write(0b1).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();

    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b1).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();
    writer.write(0b0).unwrap();

    assert_eq!(buf, [0b10011000, 0b00010000]);
}

#[test]
fn bit_reader_1() {
    let data = [0b10011000, 0b00010000];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);

    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
}

#[test]
fn bit_reader_align() {
    let data = [0b10011000, 0b00010000];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    reader.align();

    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
    assert_eq!(reader.read(1).unwrap(), 0b0);
}

#[test]
fn bit_reader_varying_bit_sizes() {
    let data = [0b10011000, 0b00011111, 0b10101001];
    let mut reader = BitReader::new(&data);
    assert_eq!(reader.read(4).unwrap(), 0b1001);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(4).unwrap(), 0b0000);
    assert_eq!(reader.read(5).unwrap(), 0b00111);
    assert_eq!(reader.read(1).unwrap(), 0b1);
    assert_eq!(reader.read(2).unwrap(), 0b11);
    assert_eq!(reader.read(7).unwrap(), 0b0101001);
}

#[test]
fn bit_writer_rejects_invalid_sizes() {
    let mut buf = [0_u8; 4];
    assert!(BitWriter::new(&mut buf, 0).is_none());
    assert!(BitWriter::new(&mut buf, 33).is_none());
}

#[test]
fn bit_reader_rejects_invalid_sizes() {
    let data = [0xff];
    let mut reader = BitReader::new(&data);
    assert!(reader.read(0).is_none());
    assert!(reader.read(33).is_none());
}

#[test]
fn bit_writer_round_trip_all_bit_sizes() {
    for bit_size in 1_u8..=32 {
        let mask = bit_mask(bit_size);
        let sample_count = if bit_size > 16 { 4 } else { 6 };
        let values: Vec<u32> = (0..sample_count)
            .map(|i| {
                let seed = 0x9E37_u32.wrapping_mul(i as u32 + 1) ^ (bit_size as u32 * 0x45);
                seed & mask
            })
            .collect();

        let total_bits = bit_size as usize * values.len();
        let mut buf = vec![0_u8; total_bits.div_ceil(8)];
        let mut writer = BitWriter::new(&mut buf, bit_size).unwrap();

        for value in &values {
            writer.write(*value).unwrap();
        }

        let mut reader = BitReader::new(&buf);
        for expected in &values {
            assert_eq!(
                reader.read(bit_size).unwrap(),
                *expected,
                "round-trip failed for bit size {bit_size}"
            );
        }
    }
}

#[test]
fn bit_writer_round_trip_12_and_25_bits() {
    for &bit_size in &[12_u8, 25_u8] {
        let mask = bit_mask(bit_size);
        let values: Vec<u32> = (0..5)
            .map(|i| ((0xABCDE_u32.wrapping_mul(i + 1)) ^ (bit_size as u32)) & mask)
            .collect();

        let total_bits = bit_size as usize * values.len();
        let mut buf = vec![0_u8; total_bits.div_ceil(8)];
        let mut writer = BitWriter::new(&mut buf, bit_size).unwrap();

        for value in &values {
            writer.write(*value).unwrap();
        }

        let mut reader = BitReader::new(&buf);
        for expected in &values {
            assert_eq!(
                reader.read(bit_size).unwrap(),
                *expected,
                "round-trip failed for bit size {bit_size}"
            );
        }
    }
}
