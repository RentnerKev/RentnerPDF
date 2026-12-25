use super::{Filter, Meter, Params, Refusal, measure, measure_flate, packed_hex, replay};

#[test]
fn packed_hex_matches_replay_and_keeps_its_work_charge() {
    for raw in [b"FE007ac1".as_slice(), b"626F6F6B>", b"", b">"] {
        let params = Params::default();
        let expected = replay(raw, Filter::AsciiHex, params);
        assert_eq!(packed_hex(raw, u64::MAX), expected);
        let work = (2 * raw.len() + expected.as_ref().map_or(0, Vec::len)) as u64;
        let mut meter = Meter::new(work);
        let mut decoded = Vec::new();
        assert!(
            measure(
                raw,
                &[(Filter::AsciiHex, params)],
                &mut meter,
                Some(&mut decoded)
            )
            .is_ok()
        );
        assert_eq!(Some(decoded), expected);
        assert_eq!(meter.used(), work);
    }
    // Unpacked, odd and terminated inputs keep the interpreter's decoding behavior.
    for raw in [b"00 7a".as_slice(), b"7", b"00>FF"] {
        assert!(packed_hex(raw, u64::MAX).is_none());
    }
}

#[test]
fn irregular_flate_keeps_the_conservative_fallback_charge() {
    // A zlib stream containing "abc" with a mismatched Adler-32.
    let input = b"\x78\x01\x01\x03\x00\xfc\xffabc\x02\x4d\x01\x26";
    let chain = [(Filter::Flate, Params::default())];
    let expected = input.len() as u64 * (1 + Filter::Flate.ratio()) + 3;
    let mut meter = Meter::new(expected);
    assert_eq!(measure(input, &chain, &mut meter, None), Ok(()));
    assert_eq!(meter.used(), expected);
    assert_eq!(
        measure(input, &chain, &mut Meter::new(expected - 1), None),
        Err(Refusal::Budget),
    );
    let expected = expected + input.len() as u64;
    let mut output = Vec::new();
    let mut meter = Meter::new(expected);
    assert_eq!(
        measure(input, &chain, &mut meter, Some(&mut output)),
        Ok(())
    );
    assert_eq!(meter.used(), expected);
    assert_eq!(
        Some(output),
        replay(input, Filter::Flate, Params::default())
    );
}

#[test]
fn materialized_flate_preserves_bytes_and_replay_work_charge() {
    let params = Params::default();
    let chain = [(Filter::Flate, params)];
    for raw in [
        b"\x01\x03\x00\xfc\xffabc".as_slice(),
        b"\x78\x01\x01\x03\x00\xfc\xffabc\x02\x4d\x01\x27",
    ] {
        let work = (raw.len() * 2 + 3) as u64;
        let mut meter = Meter::new(work);
        let mut output = Vec::new();
        assert_eq!(measure(raw, &chain, &mut meter, Some(&mut output)), Ok(()));
        assert_eq!(Some(output), replay(raw, Filter::Flate, params));
        assert_eq!(meter.used(), work);
        assert_eq!(
            measure(
                raw,
                &chain,
                &mut Meter::new(work - 1),
                Some(&mut Vec::new())
            ),
            Err(Refusal::Budget),
        );
    }
}

#[test]
fn materialized_multiblock_flate_matches_the_pdf_filter() {
    let stored_then_fixed = b"\x00\x01\x00\xfe\xffA\x8b\x00\x00";
    // A 15-bit maximum with a one-bit end symbol exercises the alignment
    // between a dynamic block and a following fixed or stored block.
    let dynamic_then_fixed = b"\x04\xe0\x81\x92\x24\x49\x92\x24\xc9\x12\x8b\x9a\x47\x56\xcf\xde\x7b\xff\xff\xb9\x08\x65\x11\x00";
    let dynamic_then_stored = b"\x04\xe0\x81\x92\x24\x49\x92\x24\xc9\x12\x8b\x9a\x47\x56\xcf\xde\x7b\xff\xff\xb9\x08\x25\x03\x00\xfc\xffabc";
    let zlib = [
        b"\x78\x01".as_slice(),
        dynamic_then_fixed,
        b"\x00\x5b\x00\x59",
    ]
    .concat();
    let params = Params::default();
    let chain = [(Filter::Flate, params)];
    for (raw, bytes) in [
        (stored_then_fixed.as_slice(), b"AX".as_slice()),
        (dynamic_then_fixed, b"\0\0X"),
        (dynamic_then_stored, b"\0\0abc"),
        (zlib.as_slice(), b"\0\0X"),
    ] {
        let mut decoded = Vec::new();
        let result = measure_flate(raw, |chunk| {
            decoded.extend_from_slice(chunk);
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert_eq!(decoded, bytes);

        let work = (raw.len() * 2 + bytes.len()) as u64;
        let mut output = Vec::new();
        let mut meter = Meter::new(work);
        assert_eq!(measure(raw, &chain, &mut meter, Some(&mut output)), Ok(()));
        assert_eq!(Some(output), replay(raw, Filter::Flate, params));
        assert_eq!(meter.used(), work);
        assert_eq!(
            measure(
                raw,
                &chain,
                &mut Meter::new(work - 1),
                Some(&mut Vec::new())
            ),
            Err(Refusal::Budget),
        );
    }
}

/// Data for every filter: valid streams, and some with a byte changed, added or missing.
fn samples(filter: Filter) -> Vec<Vec<u8>> {
    let long = b"J,g]g3$]7KIKEO".repeat(4000);
    let valid: Vec<Vec<u8>> = match filter {
        Filter::AsciiHex => vec![b"48 65 6C\n6c 6F 7>".to_vec(), b"4865 6".repeat(9000)],
        Filter::Ascii85 => vec![b"87cURD]i,\"Ebo80~>".to_vec(), b"zz 5l z~>".to_vec(), long],
        Filter::RunLength => vec![
            [&[2, 1, 2, 3, 254, 9, 0, 7, 129, 5][..], &[128]].concat(),
            [129, 3].repeat(700),
            [&[127][..], &[42; 128]].concat().repeat(300),
        ],
        // The example of the PDF specification, and codes of nine bits that only repeat.
        Filter::Lzw => vec![
            vec![0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01],
            [&[0x80, 0x0B, 0x60][..], &[0x50; 6000]].concat(),
        ],
        Filter::Flate => vec![b"\x01\x03\x00\xfc\xffabc".to_vec()],
        Filter::Crypt | Filter::Image => Vec::new(),
    };
    let mut all = valid.clone();
    for data in valid {
        let middle = data.len() / 2;
        for byte in [0, b'~', b'x', 0xFF, 128] {
            let mut changed = data.clone();
            changed[middle] = byte;
            all.push(changed.clone());
            changed.insert(middle, byte);
            all.push(changed);
        }
        all.push(data[..middle].to_vec());
        all.push(data[..data.len() - 1].to_vec());
    }
    all.push(Vec::new());
    all
}

const FILTERS: [(&str, Filter); 5] = [
    ("ASCIIHexDecode", Filter::AsciiHex),
    ("ASCII85Decode", Filter::Ascii85),
    ("RunLengthDecode", Filter::RunLength),
    ("LZWDecode", Filter::Lzw),
    ("FlateDecode", Filter::Flate),
];

// The budget protects everything after it only if no filter writes more than was counted.
#[test]
fn filters_never_write_more_than_the_meter_counted() {
    for (name, filter) in FILTERS {
        assert_eq!(Filter::from_name(name.as_bytes()), Some(filter));
        for data in samples(filter) {
            for early_change in [true, false] {
                let params = Params {
                    early_change,
                    ..Params::default()
                };
                let chain = [(filter, params)];
                let mut counted = Meter::new(u64::MAX);
                assert_eq!(measure(&data, &chain, &mut counted, None), Ok(()));
                let read = data.len() as u64;
                let decoded = replay(&data, filter, params);
                let written = decoded.as_ref().map_or(0, Vec::len) as u64;
                assert!(counted.used() >= read + written, "{name}: {data:02X?}");

                let mut output = b"unchanged".to_vec();
                let mut meter = Meter::new(u64::MAX);
                assert_eq!(
                    measure(&data, &chain, &mut meter, Some(&mut output)),
                    Ok(())
                );
                let expected = decoded.unwrap_or_else(|| b"unchanged".to_vec());
                assert_eq!(output, expected, "{name}");
                // A budget below the work is refused.
                if meter.used() > 0 {
                    let mut small = Meter::new(meter.used() - 1);
                    let result = measure(&data, &chain, &mut small, Some(&mut output));
                    assert_eq!(result, Err(Refusal::Budget), "{name}");
                }
            }
        }
    }
}

#[test]
fn chained_filters_are_decoded_one_after_another() {
    let params = Params::default();
    // "Hello" in base 85, written as hexadecimal digits.
    let hex: Vec<u8> = b"87cURDZ~>"
        .iter()
        .flat_map(|byte| format!("{byte:02x}").into_bytes())
        .collect();
    let chain = [(Filter::AsciiHex, params), (Filter::Ascii85, params)];
    for crypt in [false, true] {
        let mut chain = chain.to_vec();
        if crypt {
            // Data is decrypted before this point.
            chain.insert(0, (Filter::Crypt, params));
        }
        let mut output = Vec::new();
        let mut meter = Meter::new(u64::MAX);
        assert_eq!(measure(&hex, &chain, &mut meter, Some(&mut output)), Ok(()));
        assert_eq!(output, b"Hello");
    }
    // Image filters and later crypt filters leave the data to others.
    for other in [Filter::Image, Filter::Crypt] {
        let mut output = Vec::new();
        let chain = [chain[0], (other, params)];
        let mut meter = Meter::new(u64::MAX);
        assert_eq!(measure(&hex, &chain, &mut meter, Some(&mut output)), Ok(()));
        assert!(output.is_empty());
    }
    let long = [chain[0]; 33];
    let refusal = measure(&hex, &long, &mut Meter::new(u64::MAX), None);
    assert!(matches!(refusal, Err(Refusal::Structure(_))), "{refusal:?}");
    assert_eq!(Filter::from_name(b"Unknown"), None);
}

#[test]
fn predictors_are_counted_and_limited() {
    // Two rows of three bytes, each one "up" from the row above.
    let rows = b"\x01\x08\x00\xf7\xff\x02\x01\x02\x03\x02\x01\x01\x01";
    let params = Params {
        predictor: 12,
        columns: 3,
        ..Params::default()
    };
    let mut output = Vec::new();
    let mut meter = Meter::new(u64::MAX);
    let chain = [(Filter::Flate, params)];
    assert_eq!(measure(rows, &chain, &mut meter, Some(&mut output)), Ok(()));
    assert_eq!(output, [1, 2, 3, 2, 3, 4]);
    for params in [
        Params {
            columns: 0,
            ..params
        },
        Params {
            columns: usize::MAX,
            ..params
        },
        Params {
            columns: super::MAX_PREDICTOR_ROW + 1,
            ..params
        },
        Params {
            colors: 32,
            bits: 16,
            ..params
        },
    ] {
        let chain = [(Filter::Lzw, params)];
        let result = measure(rows, &chain, &mut Meter::new(u64::MAX), None);
        assert_eq!(result, Err(Refusal::Predictor), "{params:?}");
    }
}
