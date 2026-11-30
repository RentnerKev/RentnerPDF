mod common;

use common::{check, lines_text};
use pagination_spike::flex::{RowItem, RowItemKind, layout_row};
use pagination_spike::{
    Content, Document, Layout, PageSpec, PlacedKind, Reason, TextStyle, paginate, render::render,
    samples,
};

fn document(body: Vec<Content>) -> Document {
    Document {
        page: PageSpec::A4,
        header_text: "Test".into(),
        body,
    }
}

fn layout(document: &Document) -> Layout {
    let layout = paginate(document).expect("pagination");
    check(document, &layout).expect("invariants");
    layout
}

fn paragraph(id: u32, lines: usize) -> Content {
    Content::Paragraph {
        id,
        text: lines_text(lines),
        style: TextStyle::BODY,
    }
}

fn page_of(layout: &Layout, item: u32) -> Option<usize> {
    layout.pages.iter().find_map(|page| {
        page.fragments
            .iter()
            .any(|fragment| match fragment.kind {
                PlacedKind::Lines { item: id, .. } | PlacedKind::Image { item: id, .. } => {
                    id == item
                }
                _ => false,
            })
            .then_some(page.number)
    })
}

fn has(layout: &Layout, item: u32, reason: Reason) -> bool {
    layout
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.item == item && diagnostic.reason == reason)
}

#[test]
fn text_helper_produces_exact_line_counts() {
    let lines = pagination_spike::text::wrap(&lines_text(5), 10.0, PageSpec::A4.content_width());
    assert_eq!(lines.len(), 5);
}

#[test]
fn table_repeats_header_and_carries_totals_across_pages() {
    let document = samples::large_table(500);
    let layout = layout(&document);
    assert!(layout.pages.len() > 3);
    for page in &layout.pages {
        let body: Vec<_> = page.fragments.iter().filter(|f| f.kind.is_body()).collect();
        assert!(matches!(body[0].kind, PlacedKind::TableHeader { .. }));
        if page.number > 1 {
            assert!(matches!(body[1].kind, PlacedKind::BroughtForward { .. }));
        }
        if page.number < layout.pages.len() {
            assert!(matches!(
                body.last().unwrap().kind,
                PlacedKind::CarriedForward { .. }
            ));
        }
    }
}

#[test]
fn heading_keeps_with_next_item() {
    // 46 lines (644 pt) + gap leave room for the heading but not for two lines.
    let document = document(vec![
        paragraph(1, 46),
        Content::Heading {
            id: 2,
            text: "Next section".into(),
            style: TextStyle::HEADING,
        },
        paragraph(3, 10),
    ]);
    let layout = layout(&document);
    assert_eq!(page_of(&layout, 2), Some(2));
    assert_eq!(page_of(&layout, 3), Some(2));
    assert!(has(&layout, 2, Reason::KeepWithNext));
}

#[test]
fn widows_and_orphans_adjust_the_split() {
    // 44 lines leave room for 4 lines; a 5-line paragraph splits 3/2, not 4/1.
    let document = document(vec![paragraph(1, 44), paragraph(2, 5)]);
    let layout = layout(&document);
    let split: Vec<usize> = layout
        .pages
        .iter()
        .flat_map(|page| page.fragments.iter())
        .filter_map(|fragment| match &fragment.kind {
            PlacedKind::Lines { item: 2, lines, .. } => Some(lines.len()),
            _ => None,
        })
        .collect();
    assert_eq!(split, vec![3, 2]);
    assert!(has(&layout, 2, Reason::WidowsOrphans));
}

#[test]
fn oversized_image_is_forced_once_and_pagination_terminates() {
    let document = document(vec![
        paragraph(1, 3),
        Content::Image {
            id: 2,
            height: 2000.0,
        },
        paragraph(3, 3),
    ]);
    let layout = layout(&document);
    assert_eq!(layout.pages.len(), 3);
    assert!(has(&layout, 2, Reason::DoesNotFit));
    assert!(has(&layout, 2, Reason::ForcedOversize));
}

#[test]
fn keep_group_moves_as_a_whole() {
    let document = document(vec![
        paragraph(1, 40),
        Content::Keep {
            id: 2,
            children: vec![
                paragraph(3, 5),
                Content::Image {
                    id: 4,
                    height: 80.0,
                },
            ],
        },
    ]);
    let layout = layout(&document);
    assert_eq!(page_of(&layout, 3), Some(2));
    assert_eq!(page_of(&layout, 4), Some(2));
    assert!(has(&layout, 2, Reason::KeepTogether));
}

#[test]
fn page_break_starts_a_new_page_but_not_at_the_top() {
    let document = document(vec![
        Content::PageBreak,
        paragraph(1, 2),
        Content::PageBreak,
        paragraph(2, 2),
    ]);
    let layout = layout(&document);
    assert_eq!(layout.pages.len(), 2);
    assert_eq!(page_of(&layout, 1), Some(1));
    assert_eq!(page_of(&layout, 2), Some(2));
}

#[test]
fn flex_row_distributes_width_with_taffy() {
    let items = [
        RowItem {
            grow: 1.0,
            basis: Some(0.0),
            kind: RowItemKind::Text {
                text: "short",
                font_size: 10.0,
                line_height: 14.0,
            },
        },
        RowItem {
            grow: 2.0,
            basis: Some(0.0),
            kind: RowItemKind::Text {
                text: &lines_text(3),
                font_size: 10.0,
                line_height: 14.0,
            },
        },
        RowItem {
            grow: 0.0,
            basis: Some(80.0),
            kind: RowItemKind::Fixed { height: 40.0 },
        },
    ];
    let row = layout_row(&items, 483.0, 10.0);
    let [first, second, image] = row.items[..] else {
        panic!("three items")
    };
    assert!((image.width - 80.0).abs() < 0.5);
    assert!(
        (second.width - 2.0 * first.width).abs() < 1.0,
        "{first:?} {second:?}"
    );
    assert!((first.x + first.width + 10.0 - second.x).abs() < 0.5);
    assert!((row.height - second.height).abs() < 0.5);
    assert!(second.height > first.height);
}

#[test]
fn account_statement_sample_renders_to_pdf() {
    let document = samples::account_statement();
    let layout = layout(&document);
    let pdf = render(&layout, &document.page).expect("render");
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(has(&layout, 13, Reason::ForcedOversize));
}
