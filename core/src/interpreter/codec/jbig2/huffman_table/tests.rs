use super::*;
use crate::interpreter::codec::jbig2::error::DecodeError;

/// Packs a string of `0` and `1` MSB-first into bytes, padding the last byte with zeros.
fn bits(code: &str) -> Vec<u8> {
    let bits: Vec<u8> = code
        .bytes()
        .filter(|b| *b != b' ')
        .map(|b| b - b'0')
        .collect();

    bits.chunks(8)
        .map(|chunk| {
            chunk
                .iter()
                .enumerate()
                .fold(0, |byte, (i, bit)| byte | (bit << (7 - i)))
        })
        .collect()
}

fn decode(table: &HuffmanTable, code: &str) -> Result<Option<i32>> {
    table.decode(&mut Reader::new(&bits(code)))
}

#[test]
fn table_b1() {
    assert_eq!(decode(&TABLE_B1, "0 0101"), Ok(Some(5)));
    assert_eq!(decode(&TABLE_B1, "10 00000001"), Ok(Some(17)));
    assert_eq!(decode(&TABLE_B1, "110 1111111111111111"), Ok(Some(65807)));
    assert_eq!(
        decode(&TABLE_B1, &format!("111 {:032b}", 7)),
        Ok(Some(65815))
    );
}

// The lines of table B.15, whose codes the prefix code assignment reproduces.
fn table_b15_lines() -> Vec<TableLine> {
    vec![
        TableLine::new(-24, 7, 4),
        TableLine::new(-8, 6, 2),
        TableLine::new(-4, 5, 1),
        TableLine::new(-2, 4, 0),
        TableLine::new(-1, 3, 0),
        TableLine::new(0, 1, 0),
        TableLine::new(1, 3, 0),
        TableLine::new(2, 4, 0),
        TableLine::new(3, 5, 1),
        TableLine::new(5, 6, 2),
        TableLine::new(9, 7, 4),
        TableLine::lower(-25, 7, 32),
        TableLine::upper(25, 7, 32),
    ]
}

#[test]
fn table_b15_matches_the_built_table() {
    let built = HuffmanTable::build(&table_b15_lines()).unwrap();
    let cases = [
        ("0", 0),
        ("100", -1),
        ("101", 1),
        ("1100", -2),
        ("1101", 2),
        ("11100 1", -3),
        ("11101 1", 4),
        ("111100 11", -5),
        ("111101 00", 5),
        ("1111100 0000", -24),
        ("1111101 1111", 24),
    ];

    for (code, value) in cases {
        assert_eq!(decode(&TABLE_B15, code), Ok(Some(value)), "{code}");
        assert_eq!(decode(&built, code), Ok(Some(value)), "{code}");
    }

    for (code, value) in [("1111110", -25 - 3), ("1111111", 25 + 3)] {
        let code = format!("{code} {:032b}", 3);
        assert_eq!(decode(&TABLE_B15, &code), Ok(Some(value)), "{code}");
        assert_eq!(decode(&built, &code), Ok(Some(value)), "{code}");
    }
}

#[test]
fn out_of_band_and_truncated_codes() {
    // B.2 ends with the out-of-band code 111111.
    assert_eq!(decode(&TABLE_B2, "111111"), Ok(None));
    assert_eq!(
        TABLE_B2.decode_no_oob(&mut Reader::new(&bits("111111"))),
        Err(DecodeError::Huffman(HuffmanError::UnexpectedOob))
    );
    assert_eq!(
        TABLE_B1.decode(&mut Reader::new(&[])),
        Err(DecodeError::Parse(ParseError::UnexpectedEof))
    );
}
