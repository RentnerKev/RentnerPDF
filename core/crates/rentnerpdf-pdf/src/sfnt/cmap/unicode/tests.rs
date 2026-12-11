#![allow(clippy::unwrap_used, reason = "synthetic font tables")]

use super::{Data, UnicodeMap};

fn push_u24(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes()[1..]);
}

fn nominal(first: u16, glyphs: &[u16]) -> Vec<u8> {
    let mut data = Vec::new();
    for value in [
        6,
        10 + glyphs.len() as u16 * 2,
        0,
        first,
        glyphs.len() as u16,
    ] {
        data.extend_from_slice(&value.to_be_bytes());
    }
    for glyph in glyphs {
        data.extend_from_slice(&glyph.to_be_bytes());
    }
    data
}

fn variants(wide: bool, selector: char, defaults: char, explicit: &[(char, u32)]) -> Vec<u8> {
    let mut data = Vec::new();
    let format: u16 = if wide { 15 } else { 14 };
    let record_size: usize = if wide { 6 } else { 5 };
    let length = 33 + record_size * explicit.len();
    data.extend_from_slice(&format.to_be_bytes());
    data.extend_from_slice(&(length as u32).to_be_bytes());
    data.extend_from_slice(&1_u32.to_be_bytes());
    push_u24(&mut data, u32::from(selector));
    data.extend_from_slice(&21_u32.to_be_bytes());
    data.extend_from_slice(&29_u32.to_be_bytes());
    data.extend_from_slice(&1_u32.to_be_bytes());
    push_u24(&mut data, u32::from(defaults));
    data.push(0);
    data.extend_from_slice(&(explicit.len() as u32).to_be_bytes());
    for &(base, glyph) in explicit {
        push_u24(&mut data, u32::from(base));
        if wide {
            push_u24(&mut data, glyph);
        } else {
            data.extend_from_slice(&(glyph as u16).to_be_bytes());
        }
    }
    data
}

fn table(subtables: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut data = vec![0, 0];
    data.extend_from_slice(&(subtables.len() as u16).to_be_bytes());
    let mut offset = 4 + 8 * subtables.len();
    for (platform, encoding, subtable) in subtables {
        data.extend_from_slice(&platform.to_be_bytes());
        data.extend_from_slice(&encoding.to_be_bytes());
        data.extend_from_slice(&(offset as u32).to_be_bytes());
        offset += subtable.len();
    }
    for (_, _, subtable) in subtables {
        data.extend_from_slice(subtable);
    }
    data
}

fn font(tables: &[(&[u8; 4], Vec<u8>)]) -> UnicodeMap {
    let mut data = vec![0; 12];
    data[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    data[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    let mut offset = 12 + 16 * tables.len();
    for (tag, contents) in tables {
        data.extend_from_slice(*tag);
        data.extend_from_slice(&0_u32.to_be_bytes());
        data.extend_from_slice(&(offset as u32).to_be_bytes());
        data.extend_from_slice(&(contents.len() as u32).to_be_bytes());
        offset += contents.len();
    }
    for (_, contents) in tables {
        data.extend_from_slice(contents);
    }
    UnicodeMap::new(Data::from(data), 0).unwrap()
}

#[test]
fn dmap_overrides_nominal_and_variant_lookups() {
    let selector = '\u{fe0f}';
    let cmap = table(&[
        (3, 1, nominal(65, &[1, 2, 3])),
        (0, 5, variants(true, selector, 'A', &[('B', 0x123456)])),
        (0, 5, variants(false, selector, 'A', &[('B', 12)])),
    ]);
    let dmap = table(&[
        (3, 1, nominal(65, &[7, 0, 9])),
        (0, 5, variants(false, selector, 'A', &[('C', 0)])),
    ]);
    let map = font(&[(b"DMAP", dmap), (b"cmap", cmap)]);
    assert_eq!(map.map('A').unwrap().to_u32(), 7);
    assert_eq!(map.map('B').unwrap().to_u32(), 2);
    assert_eq!(map.map_variant('A', selector).unwrap().to_u32(), 7);
    assert_eq!(map.map_variant('B', selector).unwrap().to_u32(), 0x123456);
    assert!(map.map_variant('C', selector).is_none());
    assert!(map.map_variant('A', '\u{fe0e}').is_none());
}

#[test]
fn unicode_lookup_preserves_symbol_and_mac_roman_fallbacks() {
    let symbol = table(&[(3, 0, nominal(0xf041, &[12]))]);
    assert_eq!(font(&[(b"cmap", symbol)]).map('A').unwrap().to_u32(), 12);

    let mac_roman = table(&[(1, 0, nominal(0x80, &[15]))]);
    let mac_roman = font(&[(b"cmap", mac_roman)]);
    assert_eq!(mac_roman.map('Ä').unwrap().to_u32(), 15);
    assert!(mac_roman.map('中').is_none());
}
