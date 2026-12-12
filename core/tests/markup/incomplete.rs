//! React's markers of an incomplete render, as React 19.0 and 19.3 write
//! them for failed, aborted and pending Suspense boundaries.

use rentnerpdf::ErrorCode;

use crate::support::{error, page};

#[test]
fn failed_boundaries_are_incomplete_renders() {
    // React 19.0 after an error inside a boundary or an aborted render.
    let markup = page(
        "<rpdf-view><!--$!--><template></template><rpdf-text>Loading…</rpdf-text><!--/$--></rpdf-view>",
    );
    let error = error(&markup);
    assert_eq!(error.code(), ErrorCode::IncompleteRender, "{error}");
    assert!(error.message().contains("<!--$!-->"), "{error}");
}

#[test]
fn pending_boundaries_are_incomplete_renders() {
    // React 19.3 after an aborted render: a pending boundary, its fallback
    // and a trailing script.
    let markup = format!(
        "{}<script>$RX=function(){{}}</script>",
        page(r#"<!--$?--><template id="B:0"></template><rpdf-text>Loading…</rpdf-text><!--/$-->"#)
    );
    let error = error(&markup);
    assert_eq!(error.code(), ErrorCode::IncompleteRender, "{error}");
    assert!(error.message().contains("<!--$?-->"), "{error}");
}

#[test]
fn markers_with_data_are_incomplete_renders_too() {
    for marker in ["$!", "$?", "$!B:1", "$?digest"] {
        let error = error(&page(&format!("<!--{marker}-->")));
        assert_eq!(
            error.code(),
            ErrorCode::IncompleteRender,
            "{marker}: {error}"
        );
    }
}

#[test]
fn completed_boundaries_and_other_comments_are_fine() {
    let markup = page("<!--$--><rpdf-text>Done</rpdf-text><!--/$--><!--&--><!--/&--><!-- $! -->");
    crate::support::decode(&markup).expect("complete markup");
}

#[test]
fn an_empty_prelude_has_no_document() {
    // React 19.3 resolves an aborted render whose shell suspended with an
    // empty prelude.
    for markup in ["", "   ", "<!-- -->"] {
        let error = error(markup);
        assert_eq!(
            error.code(),
            ErrorCode::InvalidDocument,
            "{markup:?}: {error}"
        );
        assert!(error.message().contains("<rpdf-document>"), "{error}");
    }
}
