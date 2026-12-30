//! `debugLayout`: the boxes of the layout drawn over the pages, in finished
//! PDFs and in the live preview, in JSON and in markup.
mod common;

use common::{assert_error, contains, engine, engine_options, tagged_page_contents};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, RenderInput, WarningCode};

/// A document with `fields` and a box with a margin, a border and padding.
fn document(fields: &str) -> String {
    format!(
        r#"{{"v":1,{fields}"pages":[{{"className":"p-4","header":{{"t":"text","text":"Header"}},
            "children":[{{"t":"view","className":"m-2 border p-2","children":[{{"t":"text","text":"Text"}}]}}]}}]}}"#
    )
}

#[test]
fn a_document_without_frames_keeps_its_bytes() {
    let plain = engine().render(&document("")).expect("render");
    let off = engine().render(&document(r#""debugLayout":false,"#));
    assert!(plain == off.expect("render"));
    let on = engine().render(&document(r#""debugLayout":true,"#));
    assert!(plain != on.expect("render"));
}

#[test]
fn the_result_warns_also_in_strict_mode() {
    let engine = Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine");
    let output = engine
        .render_detailed(&document(r#""debugLayout":true,"#))
        .expect("a warning only");
    let [warning] = output.warnings.as_slice() else {
        panic!("{:?}", output.warnings);
    };
    assert_eq!(warning.code(), WarningCode::DebugLayout);
    assert_eq!(warning.code().as_str(), "DEBUG_LAYOUT");
    assert!(warning.message().contains("`debugLayout`"));
    assert_eq!(warning.path(), None);
}

#[test]
fn a_standard_does_not_allow_frames() {
    let json = document(
        r#""debugLayout":true,"standards":["pdf-a-3b"],"meta":{"creationDate":"2026-12-01"},"#,
    );
    let error = engine().render(&json).expect_err("PDF/A");
    assert_error(&error, ErrorCode::StandardViolation, "debugLayout");
    assert!(error.message().contains("pdf-a-3b"), "{error}");
    // Only the finished file has to follow the standard.
    #[cfg(feature = "live-preview")]
    {
        let preview = engine().render_preview_detailed(RenderInput::new(json.as_bytes()), "");
        assert!(preview.expect("preview").pdf.starts_with(b"RPDL"));
        // The PDF that some previews show instead claims no standard, here
        // for a viewer of another version.
        const OTHER_VERSION: &str = "AAA";
        let preview =
            engine().render_preview_detailed(RenderInput::new(json.as_bytes()), OTHER_VERSION);
        let preview = preview.expect("a preview as a PDF");
        assert!(preview.pdf.starts_with(b"%PDF"));
        assert!(!contains(&preview.pdf, "pdfaid:part"));
        assert_eq!(preview.warnings[0].code(), WarningCode::DebugLayout);
        let plain = json.replace(r#""debugLayout":true,"#, "");
        let preview =
            engine().render_preview_detailed(RenderInput::new(plain.as_bytes()), OTHER_VERSION);
        assert!(contains(&preview.expect("preview").pdf, "pdfaid:part"));
    }
}

#[test]
fn frames_are_artifacts_of_a_tagged_document() {
    let tagged = r#""tagged":true,"meta":{"lang":"en"},"#;
    let contents = |fields: &str| {
        let pdf = engine().render(&document(fields)).expect("render");
        tagged_page_contents(&pdf).concat()
    };
    let plain = contents(tagged);
    let framed = contents(&format!(r#"{tagged}"debugLayout":true,"#));
    // The same content, and only artifacts after it.
    let tags = |content: &str| content.matches("/MCID").count();
    assert_eq!(tags(&framed), tags(&plain));
    let last = framed.rfind("/MCID").expect("tagged content");
    let end = last + framed[last..].find("EMC").expect("its end");
    let frames = &framed[end + "EMC".len()..];
    assert!(frames.contains("/Artifact<</Type/Layout>>BDC"), "{frames}");
    assert_eq!(
        frames.matches(" BDC").count() + frames.matches(">>BDC").count(),
        frames.matches("EMC").count(),
        "{frames}"
    );
}

#[test]
fn markup_shows_frames_too() {
    let markup = |attribute: &str| {
        format!(
            r#"<rpdf-document{attribute}><rpdf-page class="p-4"><rpdf-view class="m-2 p-2"><rpdf-text>Text</rpdf-text></rpdf-view></rpdf-page></rpdf-document>"#
        )
    };
    let codes = |attribute: &str| -> Vec<WarningCode> {
        let markup = markup(attribute);
        let output = engine()
            .render_detailed(RenderInput::markup(markup.as_bytes()))
            .expect("render");
        output
            .warnings
            .iter()
            .map(|warning| warning.code())
            .collect()
    };
    assert_eq!(codes(r#" debug-layout="""#), [WarningCode::DebugLayout]);
    assert_eq!(codes(r#" debug-layout="false""#), []);
}

#[cfg(feature = "live-preview")]
#[test]
fn the_live_preview_draws_the_frames() {
    let preview = |fields: &str| {
        let json = document(fields);
        engine()
            .render_preview_detailed(RenderInput::new(json.as_bytes()), "")
            .expect("preview")
    };
    let (plain, framed) = (preview(""), preview(r#""debugLayout":true,"#));
    assert!(plain.pdf.starts_with(b"RPDL") && framed.pdf.starts_with(b"RPDL"));
    assert!(framed.pdf.len() > plain.pdf.len());
    assert!(plain.warnings.is_empty());
    assert_eq!(framed.warnings[0].code(), WarningCode::DebugLayout);
    assert!(!contains(&framed.pdf, "%PDF"));
}
