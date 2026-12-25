use super::{CMap, MAX_CID, read_widths, read_widths2, unicode_char};
use crate::interpreter::syntax::object::{Array, FromBytes};

fn widths(array: &[u8]) -> Vec<(u32, f32)> {
    let array = Array::from_bytes(array).expect("valid array");
    let mut widths: Vec<_> = read_widths(&array).expect("widths").into_iter().collect();
    widths.sort_by_key(|&(cid, _)| cid);
    widths
}

#[test]
fn widths_by_cid() {
    assert_eq!(
        widths(b"[1 [100 200] 5 6 300 6 [400]]"),
        [(1, 100.0), (2, 200.0), (5, 300.0), (6, 400.0)]
    );
    // An inverted range defines nothing.
    assert_eq!(widths(b"[6 5 300]"), []);
}

#[test]
fn width_ranges_stop_at_the_largest_cid() {
    let all = widths(b"[0 4294967295 500 65534 [1 2 3] 4294967295 [4]]");
    assert_eq!(all.len(), usize::try_from(MAX_CID).expect("CID count") + 1);
    assert_eq!(all[65533], (65533, 500.0));
    assert_eq!(all[65534..], [(65534, 1.0), (65535, 2.0)]);
}

#[test]
fn repeated_width_ranges_exhaust_the_budget() {
    let mut repeated = b"[".to_vec();
    for width in 1..=1000 {
        repeated.extend_from_slice(format!("0 65535 {width} ").as_bytes());
    }
    repeated.extend_from_slice(b"7 [9]]");
    let kept = widths(&repeated);
    // Two whole ranges fit; the later ones are skipped.
    assert_eq!(kept.len(), usize::try_from(MAX_CID).expect("CID count") + 1);
    assert!(kept.iter().all(|&(_, width)| width == 2.0));

    let array = Array::from_bytes(b"[0 4294967295 1 2 3 0 [4 5 6]]").expect("valid array");
    let vertical = read_widths2(&array).expect("vertical metrics");
    assert_eq!(
        vertical.len(),
        usize::try_from(MAX_CID).expect("CID count") + 1
    );
    assert_eq!(vertical.get(&0), Some(&[4.0, 5.0, 6.0]));
    assert_eq!(vertical.get(&1), Some(&[1.0, 2.0, 3.0]));
}

#[test]
fn unicode_of_four_byte_codes() {
    let cmap = CMap::parse(
        b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap
            1 begincodespacerange <00000000> <FFFFFFFF> endcodespacerange
            1 begincidrange <00010000> <000100FF> 65 endcidrange
            1 beginbfchar <00000002> <0043> endbfchar
            endcmap CMapName currentdict /CMap defineresource pop end end",
        |_| None,
    )
    .expect("valid CMap");
    assert_eq!(unicode_char(&cmap, 0x0001_0001), Some('B'));
    assert_eq!(unicode_char(&cmap, 0x0000_0002), Some('C'));
    assert_eq!(unicode_char(&cmap, 0x0002_0000), None);
}
