use super::find;

#[test]
fn find_matches_a_comparison_at_every_position() {
    let data = b"xxrefxref endstreamendstrea xref\nendstream xre";
    for needle in [&b"xref"[..], b"endstream", b"trailer", b"x", b"re"] {
        for from in 0..=data.len() + 1 {
            let expected = data.get(from..).and_then(|rest| {
                rest.windows(needle.len())
                    .position(|window| window == needle)
                    .map(|position| from + position)
            });
            assert_eq!(find(data, from, needle), expected, "{needle:?} from {from}");
        }
    }
}
