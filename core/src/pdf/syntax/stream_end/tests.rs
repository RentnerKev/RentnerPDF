use super::{StreamEnd, StreamEnds};

/// What a search from `start` finds without knowing of any other.
fn plain(data: &[u8], start: usize, length: Option<usize>) -> Option<StreamEnd> {
    let white = |byte: &u8| b"\0\t\n\x0c\r ".contains(byte);
    if let Some(end) = length.map(|length| start + length)
        && let Some(rest) = data.get(end..)
        && let Some(offset) = rest.iter().position(|byte| !white(byte))
        && rest[offset..].starts_with(b"endstream")
    {
        return Some(StreamEnd {
            data: end,
            after: end + offset + 9,
        });
    }
    let rest = data.get(start..)?;
    let position = rest.windows(9).position(|window| window == b"endstream")?;
    let length = rest[..position]
        .iter()
        .rposition(|byte| !white(byte))
        .map_or(0, |last| last + 1);
    Some(StreamEnd {
        data: start + length,
        after: start + position + 9,
    })
}

#[test]
fn searches_in_any_order_match_a_plain_search() {
    let mut data = b"a endstream  endstreamendstrea \n\0 endstream\r\n".to_vec();
    data.extend([b' '; 100]);
    data.extend(b"endstream b endstrea");
    data.extend([b'\n'; 50]);
    let positions = data.len() + 3;
    // Steps coprime to the number of positions visit all of them, each in another order.
    for step in [1, positions - 1, 7, 31, 64] {
        let mut ends = StreamEnds::default();
        for index in 0..2 * positions {
            let start = index * step % positions;
            for length in [None, Some(0), Some(5), Some(40), Some(usize::MAX)] {
                let expected = plain(&data, start, length.filter(|&length| length < 1000));
                let found = ends.find(&data, start, length);
                assert_eq!(found, expected, "{start} {length:?} step {step}");
            }
        }
        // The bytes once, and once more the white space before the keywords.
        assert!(
            ends.searched() <= 2 * data.len(),
            "{} bytes",
            ends.searched()
        );
    }
}

#[test]
fn long_white_space_is_searched_once() {
    let mut data = b"stream\n".repeat(1000);
    let white_space = data.len();
    data.extend([b' '; 10_000]);
    for tail in [&b"endstream"[..], b"x"] {
        let data = [&data[..], tail].concat();
        let mut ends = StreamEnds::default();
        for start in (0..white_space).step_by(7) {
            let end = ends.find(&data, start, Some(white_space - start));
            assert_eq!(end.is_some(), tail == b"endstream");
        }
        assert!(
            ends.searched() <= 2 * data.len(),
            "{} bytes",
            ends.searched()
        );
    }
}
