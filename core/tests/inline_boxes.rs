//! Boxes of inline text in the PDF file and what inline text cannot have.
mod common;

use common::{contains, engine_options, page_contents, render, tagged_page_contents};
use rentnerpdf::{Engine, EngineOptions, WarningCode};

fn document(class: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"text","text":["Order ",{{"t":"span","className":"{class}","text":"paid"}}," today"]}}]}}]}}"#
    )
}

/// The message of the only warning about a span with these classes.
fn warning(class: &str) -> Option<String> {
    // Strict engines too: it is no strict error.
    let engine = Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine");
    let output = engine.render_detailed(&document(class)).expect("render");
    let [warning] = output.warnings.as_slice() else {
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        return None;
    };
    assert_eq!(warning.code(), WarningCode::NoEffect);
    assert_eq!(warning.path(), Some("pages[0].children[0].text[1]"));
    Some(warning.message().to_owned())
}

#[test]
fn classes_without_an_effect_on_inline_text_are_reported() {
    for (class, properties) in [
        ("w-10", "`width` has"),
        (
            "inline-flex items-center",
            "`display` and `align-items` have",
        ),
        (
            "block h-4 max-w-20 text-center",
            "`display`, `height`, `max-width` and `text-align` have",
        ),
        ("absolute top-1", "`position` has"),
        ("my-2", "`margin-top` and `margin-bottom` have"),
        ("px-[10%]", "`padding in percent` has"),
        (
            "ml-auto my-1",
            "`margin-top`, `margin-bottom` and `margin: auto` have",
        ),
        ("outline-dashed", "`outline` has"),
        (
            "wrap-anywhere break-all hyphens-none text-balance",
            "`overflow-wrap`, `word-break`, `hyphens` and `text-wrap-style` have",
        ),
        (
            "rotate-45 truncate",
            "`transform`, `overflow` and `text-overflow` have",
        ),
        ("outline-2", "`outline` has"),
        ("align-super", "`vertical-align` has"),
        ("widows-3 orphans-3", "`widows` and `orphans` have"),
        (
            "list-disc repeat-header",
            "`repeat-header` and `list-style` have",
        ),
        (
            "object-cover object-top",
            "`object-fit` and `object-position` have",
        ),
    ] {
        let message = warning(class).unwrap_or_else(|| panic!("no warning: {class}"));
        assert!(message.starts_with(properties), "{class}: {message}");
        assert!(message.contains("inline text"), "{message}");
    }
    for class in [
        "p-1 m-1 rounded border shadow-md ring-2",
        "inline bg-linear-to-r from-red-500 to-blue-500",
        "relative underline font-bold text-sm tracking-wide opacity-50 invisible",
        "whitespace-nowrap uppercase outline-none tabular-nums",
        "mx-2 my-auto",
        "list-none",
    ] {
        assert_eq!(warning(class), None, "{class}");
    }
}

#[test]
fn a_label_keeps_its_text_in_one_piece() {
    // The padding is a part of its line, not a text of its own.
    let plain = render(&document("bg-green-100"), Vec::new()).expect("render");
    let label = render(&document("rounded-full bg-green-100 px-1"), Vec::new()).expect("render");
    let shows = |pdf: &[u8]| page_contents(pdf)[0].matches(" Tm").count();
    assert_eq!(shows(&plain), shows(&label));
    assert!(!contains(&label, "/ExtGState"));
}

#[test]
fn boxes_do_not_change_the_structure() {
    let content = |class: &str| {
        let tagged = r#"{"v":1,"tagged":true,"meta":{"title":"Order","lang":"en"},"#;
        let json = document(class).replacen(r#"{"v":1,"#, tagged, 1);
        let pdf = render(&json, Vec::new()).expect("render");
        tagged_page_contents(&pdf).concat()
    };
    let plain = content("bg-green-100");
    let label = content("rounded-full border bg-green-100 px-1 shadow-md");
    let tags = |content: &str| content.matches("/MCID").count();
    assert!(tags(&plain) > 0, "{plain}");
    assert_eq!(tags(&label), tags(&plain));
    assert_eq!(
        label.matches("BDC").count() + label.matches("BMC").count(),
        label.matches("EMC").count(),
        "{label}"
    );
}
