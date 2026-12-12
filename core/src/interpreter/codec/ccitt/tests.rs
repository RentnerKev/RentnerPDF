//! Hand-encoded T.4/T.6 data built from the code tables of the recommendations.

use super::{DecodeError, DecodeSettings, Decoder, EncodingMode, decode};

const EOL: &str = "000000000001";

#[derive(Default)]
struct Rows(Vec<Vec<u32>>);

impl Decoder for Rows {
    fn push_row(&mut self, changes: &[u32]) {
        self.0.push(changes.to_vec());
    }
}

/// Takes at most `.1` rows.
struct CappedRows(Vec<Vec<u32>>, usize);

impl Decoder for CappedRows {
    fn push_row(&mut self, changes: &[u32]) {
        assert!(self.0.len() < self.1, "a row past the limit");
        self.0.push(changes.to_vec());
    }

    fn is_full(&self) -> bool {
        self.0.len() >= self.1
    }
}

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

fn settings(columns: u32, rows: u32, encoding: EncodingMode) -> DecodeSettings {
    DecodeSettings {
        columns,
        rows,
        end_of_block: true,
        end_of_line: false,
        rows_are_byte_aligned: false,
        encoding,
    }
}

fn run(data: &[u8], settings: &DecodeSettings) -> (Result<usize, DecodeError>, Vec<Vec<u32>>) {
    let mut rows = Rows::default();
    let result = decode(data, &mut rows, settings);
    (result, rows.0)
}

#[test]
fn group3_1d_row() {
    // White 4 (1011), black 8 (000101), white 4 (1011).
    let data = bits("1011 000101 1011");
    let (result, rows) = run(&data, &settings(16, 1, EncodingMode::Group3_1D));

    assert_eq!(result, Ok(2));
    assert_eq!(rows, [vec![4, 12]]);
}

#[test]
fn group3_1d_recovers_at_the_next_eol() {
    let data = bits(
        &[
            EOL,
            // White 2 (0111), black 6 (0010).
            "0111 0010",
            EOL,
            // Not a white code: the row is damaged and filled with white.
            "000000001",
            EOL,
            // White 0 (00110101), black 8 (000101).
            "00110101 000101",
            &EOL.repeat(6),
        ]
        .concat(),
    );
    let (result, rows) = run(&data, &settings(8, 0, EncodingMode::Group3_1D));

    assert_eq!(result, Ok(18));
    assert_eq!(rows, [vec![2], vec![], vec![0]]);
}

#[test]
fn group3_2d_rows_with_rtc() {
    let rtc = [EOL, "1"].concat().repeat(6);
    let data = bits(
        &[
            EOL,
            // Tag bit 1: a 1D row of white 2 (0111) and black 6 (0010).
            "1 0111 0010",
            EOL,
            // Tag bit 0: a 2D row of two vertical V0 modes (1) copies the reference row.
            "0 1 1",
            &rtc,
        ]
        .concat(),
    );
    let (result, rows) = run(&data, &settings(8, 0, EncodingMode::Group3_2D));

    assert_eq!(result, Ok(15));
    assert_eq!(rows, [vec![2], vec![2]]);
}

#[test]
fn group4_rows_with_eofb() {
    let data = bits(
        &[
            // V0 (1) against the all-white reference row: an all-white row.
            "1",
            // Horizontal (001) with white 2 (0111) and black 4 (011), then V0 (1).
            "001 0111 011 1",
            // EOFB.
            EOL,
            EOL,
        ]
        .concat(),
    );
    let (result, rows) = run(&data, &settings(8, 0, EncodingMode::Group4));

    assert_eq!(result, Ok(5));
    assert_eq!(rows, [vec![], vec![2, 6]]);
}

#[test]
fn group4_keeps_a_truncated_row() {
    // Horizontal with white 2 and black 4, then a horizontal mode whose white run is cut off.
    let data = bits("001 0111 011 001 000");
    let (result, rows) = run(&data, &settings(8, 0, EncodingMode::Group4));

    assert_eq!(result, Ok(2));
    assert_eq!(rows, [vec![2, 6]]);
}

#[test]
fn zero_columns() {
    let (result, rows) = run(&[0xFF; 4], &settings(0, 4, EncodingMode::Group4));

    assert_eq!(result, Ok(0));
    assert!(rows.is_empty());
}

#[test]
fn group3_eol_after_long_fill() {
    // T.4 allows fill bits before an EOL: here 40 zeros, more than one 32-bit look-ahead.
    let data = bits(
        &[
            &"0".repeat(29),
            EOL,
            // White 2 (0111), black 6 (0010).
            "0111 0010",
            &EOL.repeat(6),
        ]
        .concat(),
    );
    let (result, rows) = run(&data, &settings(8, 0, EncodingMode::Group3_1D));

    assert!(result.is_ok());
    assert_eq!(rows, [vec![2]]);
}

#[test]
fn group4_full_width_rows_at_u32_max_columns() {
    // Pass mode (0001) and V0 (1) against the all-white reference row each complete a row of
    // `u32::MAX` pixels, after which the reference line search must not overflow.
    let data = bits("0001 1");
    let (result, rows) = run(&data, &settings(u32::MAX, 2, EncodingMode::Group4));

    assert_eq!(result, Ok(1));
    assert_eq!(rows, [Vec::<u32>::new(), Vec::new()]);

    // A horizontal mode (001) with white 2 (0111) and black 4 (011), then V0 to the end.
    let data = bits("001 0111 011 1");
    let (result, rows) = run(&data, &settings(u32::MAX, 1, EncodingMode::Group4));

    assert_eq!(result, Ok(2));
    assert_eq!(rows, [vec![2, 6]]);
}

#[test]
fn sink_limit_stops_unknown_rows() {
    // Every bit is a V0 row: 32 rows, of which the sink takes 3.
    for encoding in [EncodingMode::Group4, EncodingMode::Group3_2D] {
        let mut rows = CappedRows(Vec::new(), 3);
        let data = match encoding {
            EncodingMode::Group4 => vec![0xFF; 4],
            // Tag bit 0 before each 2D row.
            _ => bits(&"01".repeat(16)),
        };
        let result = decode(&data, &mut rows, &settings(1728, 0, encoding));

        assert_eq!(result, Err(DecodeError::LimitExceeded), "{encoding:?}");
        assert_eq!(rows.0.len(), 3, "{encoding:?}");
    }

    // White 8 (10011) per 1D row.
    let mut rows = CappedRows(Vec::new(), 3);
    let data = bits(&"10011".repeat(8));
    let result = decode(&data, &mut rows, &settings(8, 0, EncodingMode::Group3_1D));

    assert_eq!(result, Err(DecodeError::LimitExceeded));
    assert_eq!(rows.0.len(), 3);
}

#[test]
fn sink_limit_allows_data_that_ends_there() {
    // Two V0 rows and an EOFB.
    let mut rows = CappedRows(Vec::new(), 2);
    let data = bits(&["1 1", EOL, EOL].concat());
    let result = decode(&data, &mut rows, &settings(8, 0, EncodingMode::Group4));

    assert!(result.is_ok());
    assert_eq!(rows.0, [Vec::<u32>::new(), Vec::new()]);

    // Two 1D rows of white 8 (10011) and an RTC.
    let mut rows = CappedRows(Vec::new(), 2);
    let data = bits(&[EOL, "10011", EOL, "10011", &EOL.repeat(6)].concat());
    let result = decode(&data, &mut rows, &settings(8, 0, EncodingMode::Group3_1D));

    assert!(result.is_ok());
    assert_eq!(rows.0, [Vec::<u32>::new(), Vec::new()]);
}
