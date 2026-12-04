use serde_json::{Value, json};

use super::{lay_out, try_lay_out};
use crate::display::{DisplayItem, DisplayList, LinkTarget};
use crate::error::ErrorCode;
use crate::limits::Limits;

/// A wider reference wraps before the destination and can push it onto
/// the next page. Literal values reproduce the geometry of individual passes.
fn moving_target(start: u32, width: u32, reference: Value) -> String {
    json!({
        "v": 1,
        "pages": [{
            "size": {"width": 120, "height": 46},
            "numbering": {"start": start, "format": "upper-roman"},
            "className": "text-[10pt] leading-[10pt]",
            "children": [
                {"t": "view", "href": "#chapter", "children": [
                    {"t": "text", "className": format!("w-[{width}pt]"), "text": reference}
                ]},
                {"t": "view", "className": "h-[25pt]"},
                {"t": "text", "id": "chapter", "role": "h1", "text": "Chapter"}
            ]
        }]
    })
    .to_string()
}

fn page_texts(display: &DisplayList, page: usize) -> Vec<&str> {
    display.pages[page]
        .items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Glyphs(run) => Some(run.text.trim()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_reference_converges_after_its_target_moves() {
    let placeholder = json!(["See ", {"t": "pageReference", "target": "chapter"}]);
    let initial = lay_out(&moving_target(12, 27, json!("See ?"))).display();
    assert_eq!(initial.anchors[0].position.page, 0);
    let first_update = lay_out(&moving_target(12, 27, json!("See XII"))).display();
    assert_eq!(first_update.anchors[0].position.page, 1);

    let document = moving_target(12, 27, placeholder);
    let display = lay_out(&document).display();
    assert_eq!(display.pages.len(), 2);
    assert_eq!(page_texts(&display, 0), ["See", "XIII"]);
    assert_eq!(page_texts(&display, 1), ["Chapter"]);
    let anchor = &display.anchors[0];
    assert_eq!(anchor.position.page, 1);
    assert_eq!(display.outline[0].position, anchor.position);
    assert_eq!(
        display.pages[0].links[0].target,
        LinkTarget::Anchor(anchor.name.clone())
    );
}

#[test]
fn an_oscillating_reference_honors_the_pass_limit() {
    let wrapped = lay_out(&moving_target(8, 31, json!("See VIII"))).display();
    assert_eq!(wrapped.anchors[0].position.page, 1);
    let unwrapped = lay_out(&moving_target(8, 31, json!("See IX"))).display();
    assert_eq!(unwrapped.anchors[0].position.page, 0);

    let document = moving_target(
        8,
        31,
        json!(["See ", {"t": "pageReference", "target": "chapter"}]),
    );
    for _ in 0..2 {
        let Err(error) = try_lay_out(&document, &Limits::default()) else {
            panic!("an oscillating reference must fail");
        };
        assert_eq!(error.code(), ErrorCode::InvalidDocument);
        assert_eq!(
            error.message(),
            format!(
                "pagination did not converge after {} passes while resolving page references",
                super::super::MAX_REFERENCE_PASSES
            )
        );
    }
}

#[test]
fn references_in_regions_and_tables_follow_the_first_placed_destination() {
    let document = json!({
        "v": 1,
        "pages": [
            {
                "size": {"width": 200, "height": 100},
                "footer": {"t": "text", "text": ["Appendix ", {"t": "pageReference", "target": "appendix"}]},
                "children": [{"t": "text", "text": "Contents"}]
            },
            {
                "size": {"width": 200, "height": 100},
                "numbering": {"start": 4, "format": "lower-roman"},
                "header": {"t": "view", "className": "relative", "children": [
                    {"t": "text", "text": "Appendix"},
                    {"t": "view", "id": "appendix", "className": "absolute left-0 top-0"}
                ]},
                "children": [
                    {"t": "view", "className": "break-after-page"},
                    {"t": "table", "children": [{"t": "row", "children": [{"t": "cell", "children": [
                        {"t": "text", "id": "cell", "text": ["Starts at ", {"t": "pageReference", "target": "appendix", "format": "decimal"}]}
                    ]}]}]},
                    {"t": "text", "text": ["Cell on ", {"t": "pageReference", "target": "cell"}]}
                ]
            }
        ]
    });
    let display = lay_out(&document.to_string()).display();
    assert_eq!(display.pages.len(), 3);
    assert_eq!(page_texts(&display, 0), ["Appendix iv", "Contents"]);
    assert_eq!(
        page_texts(&display, 2),
        ["Appendix", "Starts at 4", "Cell on v"]
    );
    let anchor_page = |name| {
        display
            .anchors
            .iter()
            .find(|anchor| anchor.name == name)
            .expect("placed destination")
            .position
            .page
    };
    assert_eq!(anchor_page("appendix"), 1);
    assert_eq!(anchor_page("cell"), 2);
}
