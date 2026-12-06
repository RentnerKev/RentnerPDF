#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::borrow::Cow;

use super::Channel;
use crate::error::ErrorCode;
use crate::ir::{ChannelRange, DataChannel};

/// The three buffers a JavaScript encoder writes for `cells` and `values`.
fn buffers(cells: &[&str], values: &[f64]) -> Vec<Vec<u8>> {
    let text = cells.concat().into_bytes();
    let mut end = 0_u32;
    let mut ends = Vec::new();
    for cell in cells {
        end += u32::try_from(cell.encode_utf16().count()).unwrap();
        ends.extend_from_slice(&end.to_le_bytes());
    }
    let values = values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    vec![text, ends, values]
}

const ALL: DataChannel = DataChannel {
    text: Some(0),
    ends: Some(1),
    values: Some(2),
};

fn take(buffers: Vec<Vec<u8>>) -> Result<Channel<'static>, crate::Error> {
    let mut buffers: Vec<_> = buffers.into_iter().map(Cow::Owned).collect();
    Channel::take(Some(&ALL), &mut buffers)
}

const fn range(at: u32, len: u32) -> ChannelRange {
    ChannelRange { at, len }
}

#[test]
fn ascii_cells_are_read_in_place() {
    let channel = take(buffers(&["Datum", "", "Beleg", "42"], &[])).unwrap();
    let column = range(0, 4);
    assert_eq!(channel.text(column, 0), "Datum");
    assert_eq!(channel.text(column, 1), "");
    assert_eq!(channel.text(column, 2), "Beleg");
    assert_eq!(channel.text(column, 3), "42");
    // A second column starts where the first one's range ends.
    assert_eq!(channel.text(range(2, 2), 1), "42");
    // Outside the range: empty.
    assert_eq!(channel.text(column, 4), "");
}

#[test]
fn utf16_ends_become_byte_offsets() {
    let cells = ["Übertrag", "😀 €", "", "日本", "a"];
    let channel = take(buffers(&cells, &[])).unwrap();
    for (row, cell) in cells.iter().enumerate() {
        assert_eq!(channel.text(range(0, 5), row), *cell);
    }
}

#[test]
fn mixed_ascii_words_stop_at_cell_and_character_boundaries() {
    let cells = ["ä1234567", "", "01234567", "abcdefgh😀ijklmnop€qrstuv", "x"];
    let channel = take(buffers(&cells, &[])).unwrap();
    for (row, cell) in cells.iter().enumerate() {
        assert_eq!(channel.text(range(0, 5), row), *cell);
    }
}

#[test]
fn taking_moves_the_buffers_out() {
    let mut list: Vec<Cow<'_, [u8]>> = buffers(&["a"], &[1.0])
        .into_iter()
        .map(Cow::Owned)
        .collect();
    list.push(Cow::Borrowed(&[1, 2, 3]));
    let channel = Channel::take(Some(&ALL), &mut list).unwrap();
    assert_eq!(channel.text(range(0, 1), 0), "a");
    assert!(list[0].is_empty() && list[1].is_empty() && list[2].is_empty());
    assert_eq!(list[3].as_ref(), [1, 2, 3]);
}

#[test]
fn values_are_integers_or_empty() {
    let channel = take(buffers(
        &[],
        &[123_456.0, f64::NAN, -1.0, 9_007_199_254_740_991.0],
    ))
    .unwrap();
    let column = range(0, 4);
    assert_eq!(channel.value(column, 0), Some(123_456));
    assert_eq!(channel.value(column, 1), None);
    assert_eq!(channel.value(column, 2), Some(-1));
    assert_eq!(channel.value(column, 3), Some((1 << 53) - 1));
    assert_eq!(channel.value(column, 4), None);
}

#[test]
fn unsafe_values_are_rejected() {
    for value in [0.5, 9_007_199_254_740_992.0, f64::INFINITY, -1e300] {
        let error = take(buffers(&[], &[1.0, value])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{value}");
        assert_eq!(error.path(), Some("channel.values"));
        assert!(error.message().contains("number cell 1"), "{error}");
    }
}

#[test]
fn malformed_text_and_ends_are_rejected() {
    let mut list = buffers(&["ab"], &[]);
    list[0] = vec![0xff, b'a'];
    let error = take(list).unwrap_err();
    assert_eq!(error.path(), Some("channel.text"));

    let ends = |ends: &[u32]| ends.iter().flat_map(|end| end.to_le_bytes()).collect();
    for (text, raw, message) in [
        ("abc", ends(&[2, 1]), "before the previous"),
        ("abc", ends(&[4]), "the text has 3"),
        ("äbc", ends(&[4]), "the text has 3"),
        ("ä😀", ends(&[2]), "inside a character"),
        ("abcdefgh😀", ends(&[9]), "inside a character"),
        ("abcdefgh€", ends(&[10]), "the text has 9"),
    ] {
        let error = take(vec![text.as_bytes().to_vec(), raw, Vec::new()]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidDocument);
        assert_eq!(error.path(), Some("channel.ends"));
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn a_document_without_channel_has_no_cells() {
    let channel = Channel::take(None, &mut []).unwrap();
    assert_eq!(channel.text(range(0, 1), 0), "");
    assert_eq!(channel.value(range(0, 1), 0), None);
}
