#![allow(clippy::unwrap_used, reason = "known OpenType test fixtures")]

use skrifa::raw::tables::layout::{FeatureList, LangSys, ScriptList};
use skrifa::raw::{FontRef as ReferenceFont, TableProvider};

use super::{FontRef, LanguageSystem, Layout};

fn compare_language(actual: LanguageSystem<'_>, expected: LangSys<'_>) {
    let required = expected.required_feature_index();
    assert_eq!(actual.required_feature(), (required != u16::MAX).then_some(required));
    assert!(actual.feature_indices().eq(expected.feature_indices().iter().map(|value| value.get())));
}

fn compare_layout(layout: Layout<'_>, scripts: ScriptList<'_>, features: FeatureList<'_>, lookups: usize) {
    let actual_scripts: Vec<_> = layout.scripts().collect();
    assert_eq!(actual_scripts.len(), scripts.script_records().len());
    for ((tag, actual), expected) in actual_scripts.into_iter().zip(scripts.script_records()) {
        assert_eq!(*tag.get(), expected.script_tag().to_be_bytes());
        let expected = expected.script(scripts.offset_data()).unwrap();
        let default = expected.default_lang_sys().transpose().unwrap();
        assert_eq!(actual.default_language().is_some(), default.is_some());
        if let (Some(actual), Some(expected)) = (actual.default_language(), default) {
            compare_language(actual, expected);
        }
        let languages: Vec<_> = actual.languages().collect();
        assert_eq!(languages.len(), expected.lang_sys_records().len());
        for ((tag, actual), record) in languages.into_iter().zip(expected.lang_sys_records()) {
            assert_eq!(*tag.get(), record.lang_sys_tag().to_be_bytes());
            compare_language(actual, record.lang_sys(expected.offset_data()).unwrap());
        }
    }

    for (index, record) in features.feature_records().iter().enumerate() {
        let (tag, actual) = layout.feature(index as u16).unwrap();
        assert_eq!(*tag.get(), record.feature_tag().to_be_bytes());
        let expected = record.feature(features.offset_data()).unwrap();
        assert!(actual.lookup_indices().eq(expected.lookup_list_indices().iter().map(|value| value.get())));
    }
    assert_eq!(layout.lookup_count(), lookups);
    for index in 0..lookups {
        let lookup = layout.lookup(index as u16).unwrap();
        for subtable in 0..lookup.subtable_count() {
            assert!(lookup.subtable(subtable as u16).is_some());
        }
    }
}

#[test]
fn layout_directories_match_fontations() {
    let fonts = [
        include_bytes!("../../../../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
        include_bytes!("../../../../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf").as_slice(),
        include_bytes!("../../../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
        include_bytes!("../../../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
    ];
    for data in fonts {
        let font = FontRef::new(data).unwrap();
        let reference = ReferenceFont::new(data).unwrap();
        let gsub = reference.gsub().unwrap();
        compare_layout(
            font.gsub().unwrap(),
            gsub.script_list().unwrap(),
            gsub.feature_list().unwrap(),
            gsub.lookup_list().unwrap().lookup_offsets().len(),
        );
        if let Ok(gpos) = reference.gpos() {
            compare_layout(
                font.gpos().unwrap(),
                gpos.script_list().unwrap(),
                gpos.feature_list().unwrap(),
                gpos.lookup_list().unwrap().lookup_offsets().len(),
            );
        }
    }
}

#[test]
fn extension_lookup_uses_wide_offsets_and_has_no_recursion() {
    let mut data = vec![0; 70_008];
    let header = [
        1_u16, 1, 0, 0, 14, // GSUB 1.1 and lookup list offset.
        1, 4_464, // 32-bit feature variations offset 70000.
        1, 4, // Lookup list with one offset.
        7, 0x10, 1, 10, 4, // Lookup with a mark filter and extension subtable.
        1, 4, 1, 464, // Extension format, operation and 32-bit offset 66000.
    ];
    for (word, bytes) in header.into_iter().zip(data.as_chunks_mut::<2>().0) {
        *bytes = word.to_be_bytes();
    }
    data[66_028..66_030].copy_from_slice(&1_u16.to_be_bytes());
    let layout = Layout::read(&data, 7).unwrap();
    assert_eq!(layout.lookup_count(), 1);
    assert_eq!(layout.feature_variations().unwrap().len(), 8);
    let lookup = layout.lookup(0).unwrap();
    assert_eq!(lookup.mark_filtering_set(), Some(4));
    let (operation, subtable) = lookup.subtable(0).unwrap();
    assert_eq!(operation, 4);
    assert_eq!(&subtable[..2], &1_u16.to_be_bytes());

    // An extension cannot point to another extension.
    data[30..32].copy_from_slice(&7_u16.to_be_bytes());
    let layout = Layout::read(&data, 7).unwrap();
    assert!(layout.lookup(0).unwrap().subtable(0).is_none());
    // An offset just past the payload provides no subtable.
    data[30..32].copy_from_slice(&4_u16.to_be_bytes());
    let end_offset = (data.len() - 28) as u32;
    data[32..36].copy_from_slice(&end_offset.to_be_bytes());
    let layout = Layout::read(&data, 7).unwrap();
    assert!(layout.lookup(0).unwrap().subtable(0).is_none());
    // A truncated directory retains the header but has no readable lookups.
    let layout = Layout::read(&data[..16], 7).unwrap();
    assert_eq!(layout.lookup_count(), 0);
    assert!(layout.lookup(0).is_none());
    assert!(layout.feature_variations().is_none());
}
