//! `font-stretch` and `font-variation-settings` from classes and typed
//! styles (variable fonts, Phase 6).

use super::{issue, style, system};
use crate::ir;
use crate::style::decl::{Decl, parse_font_variation_settings};
use crate::style::inline;
use crate::warning::WarningCode;

#[test]
fn font_family_lists_preserve_quoted_commas_and_discard_empty_entries() {
    let families = crate::style::theme::parse_font_family(r#" "Noto, Sans", '', serif "#);
    let names: Vec<&str> = families.iter().map(AsRef::as_ref).collect();
    assert_eq!(names, ["Noto, Sans", "serif"]);
}

#[test]
fn font_stretch_utilities_take_keywords_percentages_and_arbitrary_values() {
    let system = system();
    for (class, percent) in [
        ("font-stretch-ultra-condensed", 50.0),
        ("font-stretch-condensed", 75.0),
        ("font-stretch-semi-expanded", 112.5),
        ("font-stretch-75%", 75.0),
        ("font-stretch-[66.5%]", 66.5),
        ("[font-stretch:150%]", 150.0),
    ] {
        assert_eq!(style(&system, class).font_stretch, Some(percent), "{class}");
    }
    for class in [
        "font-stretch-wide",
        "font-stretch-300%",
        "font-stretch-[40%]",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
}

#[test]
fn font_variation_settings_parse_quoted_tags_and_numbers() {
    let system = system();
    let settings = style(&system, "[font-variation-settings:'wght'_650,'GRAD'_50]")
        .font_variation_settings
        .expect("settings");
    let pairs: Vec<(&str, f32)> = settings
        .iter()
        .map(|setting| (setting.tag(), setting.value))
        .collect();
    assert_eq!(pairs, [("wght", 650.0), ("GRAD", 50.0)]);
    // A later value for the same axis wins; `normal` clears the settings.
    let later = parse_font_variation_settings(r#""wght" 300, "wght" 500"#).expect("valid");
    assert_eq!(later.len(), 1);
    assert_eq!(later[0].value, 500.0);
    assert!(
        parse_font_variation_settings("normal")
            .expect("valid")
            .is_empty()
    );
    for invalid in ["wght 650", "'wdth'", "'toolong' 1", "'wght' x"] {
        assert!(
            parse_font_variation_settings(invalid).is_none(),
            "{invalid}"
        );
    }
    assert_eq!(
        issue(&system, "[font-variation-settings:wght]").code,
        WarningCode::InvalidValue
    );
}

#[test]
fn typed_font_stretch_and_variation_settings_become_declarations() {
    let theme = system().theme().clone();
    let typed = ir::Style {
        font_stretch: Some(ir::FontStretch::Css("condensed".into())),
        font_variation_settings: Some("'wght' 650".into()),
        ..ir::Style::default()
    };
    let (decls, issues) = inline::declarations(&typed, &theme);
    assert!(issues.is_empty(), "{issues:?}");
    assert!(decls.contains(&Decl::FontStretch(75.0)));
    assert!(
        decls.iter().any(
            |decl| matches!(decl, Decl::FontVariationSettings(settings) if settings.len() == 1)
        )
    );
    let invalid = ir::Style {
        font_stretch: Some(ir::FontStretch::Percent(10.0)),
        font_variation_settings: Some("wght".into()),
        ..ir::Style::default()
    };
    let (decls, issues) = inline::declarations(&invalid, &theme);
    assert!(decls.is_empty());
    let properties: Vec<&str> = issues.iter().map(|issue| issue.property).collect();
    assert_eq!(properties, ["fontStretch", "fontVariationSettings"]);
}
