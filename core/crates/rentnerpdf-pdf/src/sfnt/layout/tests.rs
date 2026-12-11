#![allow(clippy::unwrap_used, reason = "known OpenType test fixtures")]

use skrifa::raw::tables::layout::{CoverageTable, FeatureList, LangSys, ScriptList};
use skrifa::raw::tables::variations::DeltaSetIndex;
use skrifa::raw::types::F2Dot14;
use skrifa::raw::{FontData, FontRead, FontRef as ReferenceFont, TableProvider};

use super::{Coverage, FontRef, LanguageSystem, Layout, Tag};
use crate::sfnt::GlyphId;

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
    include_bytes!("../../../../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf").as_slice(),
    include_bytes!("../../../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
    include_bytes!("../../../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
];

fn compare_language(actual: LanguageSystem<'_>, expected: LangSys<'_>) {
    let required = expected.required_feature_index();
    assert_eq!(
        actual.required_feature(),
        (required != u16::MAX).then_some(required)
    );
    assert!(
        actual
            .feature_indices()
            .eq(expected.feature_indices().iter().map(|value| value.get()))
    );
}

fn compare_layout(
    layout: Layout<'_>,
    scripts: ScriptList<'_>,
    features: FeatureList<'_>,
    lookups: usize,
) {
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
        assert!(
            actual.lookup_indices().eq(expected
                .lookup_list_indices()
                .iter()
                .map(|value| value.get()))
        );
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
    for data in FONTS {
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
fn coverage_and_glyph_classes_match_fontations() {
    for words in [&[1_u16, 3, 5, 6, 9][..], &[2, 2, 5, 6, 0, 9, 9, 2][..]] {
        let data: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let actual = Coverage::read(&data).unwrap();
        let expected = CoverageTable::read(FontData::new(&data)).unwrap();
        for glyph in 0..12 {
            assert_eq!(
                actual.index(GlyphId::new(glyph)),
                expected.get(skrifa::GlyphId::new(glyph))
            );
        }
    }

    let mut compared = 0;
    for data in FONTS {
        let font = FontRef::new(data).unwrap();
        let reference = ReferenceFont::new(data).unwrap();
        let (Ok(actual), Ok(expected)) = (font.gdef(), reference.gdef()) else {
            continue;
        };
        let classes = expected.glyph_class_def().transpose().unwrap();
        let mark_classes = expected.mark_attach_class_def().transpose().unwrap();
        let mark_sets = expected.mark_glyph_sets_def().transpose().unwrap();
        assert_eq!(actual.glyph_classes().is_some(), classes.is_some());
        assert_eq!(
            actual.mark_attachment_classes().is_some(),
            mark_classes.is_some()
        );
        for glyph in 0..font.num_glyphs() {
            let id = GlyphId::new(glyph);
            let expected_id = skrifa::GlyphId::new(glyph);
            assert_eq!(
                actual.glyph_classes().map(|classes| classes.class(id)),
                classes.as_ref().map(|classes| classes.get(expected_id))
            );
            assert_eq!(
                actual
                    .mark_attachment_classes()
                    .map(|classes| classes.class(id)),
                mark_classes
                    .as_ref()
                    .map(|classes| classes.get(expected_id))
            );
            if let Some(sets) = &mark_sets {
                for (index, coverage) in sets.coverages().iter().enumerate() {
                    let coverage = coverage.unwrap();
                    assert_eq!(
                        actual.mark_filtering_set(index as u16).unwrap().index(id),
                        coverage.get(expected_id)
                    );
                }
            }
            compared += 1;
        }
    }
    assert!(compared > 100);
}

#[test]
fn positioning_variation_offsets_match_fontations() {
    let data = include_bytes!("../../../../../../fixtures/fonts/fontations/Amstelvar-avar2.A.ttf");
    let font = FontRef::new(data).unwrap();
    let reference = ReferenceFont::new(data).unwrap();
    let actual = font.gdef().unwrap();
    let reference = reference.gdef().unwrap();
    let store = reference.item_var_store().unwrap().unwrap();
    let mut compared = 0;
    for value in [127.0, 400.0, 830.0] {
        let location = font.location([(Tag::new(b"wght"), value)]);
        let coords: Vec<_> = location
            .coords()
            .iter()
            .map(|coord| F2Dot14::from_bits(coord.to_bits()))
            .collect();
        for (outer, data) in store.item_variation_data().iter().enumerate() {
            let Some(Ok(data)) = data else {
                continue;
            };
            for inner in 0..data.item_count().min(64) {
                let outer = outer as u16;
                let index = DeltaSetIndex { outer, inner };
                assert_eq!(
                    actual.variation_delta(outer, inner, &location),
                    store.compute_delta(index, &coords).ok()
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 0);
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
