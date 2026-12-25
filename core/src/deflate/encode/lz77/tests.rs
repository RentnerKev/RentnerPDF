use super::*;

#[test]
fn rebasing_preserves_the_window_at_the_head_limit() {
    let mut finder = MatchFinder::default();
    finder.reset(&[0; 16]);
    let boundary = u64::from(Head::MAX);
    let old = boundary - WINDOW as u64 - 1;
    let retained = old + 1;

    assert_eq!(finder.insert(old, 0), u16::MAX);
    assert_eq!(finder.insert(retained, 1), u16::MAX);
    assert_eq!(finder.insert(boundary - 1, 2), u16::MAX);
    assert_eq!(finder.insert(boundary, 2), 1);
    assert_eq!(finder.distance(boundary, 0), u16::MAX);
    assert_eq!(finder.distance(boundary, 1), WINDOW as u16);
}

#[test]
fn a_distant_head_does_not_wrap_to_a_short_link() {
    let distance = u64::from(u16::MAX) + 2;
    let mut finder = MatchFinder::default();
    finder.reset(&[0; 16]);
    assert_eq!(finder.insert(0, 0), u16::MAX);
    assert_eq!(finder.distance(distance, 0), u16::MAX);
    assert_eq!(finder.insert(distance, 0), u16::MAX);
}

#[test]
fn repeated_resets_match_fresh_finder_output() {
    let streams = [
        b"BT /F1 10 Tf 1 0 0 1 72 720 Tm (Hello world! Hello world!) Tj ET\n".repeat(40),
        b"q 1 0 0 1 40 700 cm 0 0 500 18 re f Q BT /F1 9 Tf (Invoice #1042) Tj ET\n".repeat(50),
        b"BT /F1 10 Tf 1 0 0 1 72 720 Tm (Hello world! Hello world!) Tj ET\n".repeat(40),
        (0..2048u32)
            .map(|i| (i.wrapping_mul(37) ^ (i >> 3)) as u8)
            .collect::<Vec<_>>(),
    ];
    let mut reused = MatchFinder::default();
    let mut reused_tokens = Vec::new();
    for stream in &streams {
        reused.reset(stream);
        reused.tokenize(stream, 0, 0, &mut reused_tokens);

        let mut fresh = MatchFinder::default();
        let mut fresh_tokens = Vec::new();
        fresh.reset(stream);
        fresh.tokenize(stream, 0, 0, &mut fresh_tokens);

        assert_eq!(reused_tokens.len(), fresh_tokens.len());
        for (a, b) in reused_tokens.iter().zip(&fresh_tokens) {
            assert_eq!(a.0, b.0);
        }
    }
}
