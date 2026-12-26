//! Shadows and rings: where they are drawn around and inside of a box, what
//! is left of them at page breaks, and that the layout stays the same. Pages
//! are 200 pt wide.

use super::{lay_out, view};
use crate::display::{DisplayItem, DisplayList, DisplayPage, FillRule, ShadowItem, VectorPath};
use crate::geometry::Shape;

const BOX: &str = "ml-[20pt] mt-[20pt] h-[40pt] w-[80pt]";

fn paint_at(height: f32, children: &[String]) -> DisplayList {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}},"children":[{}]}}]}}"#,
        children.join(",")
    ))
    .display()
}

/// The first page with a box at 20, 20 of 80 by 40 points with more classes.
fn paint(classes: &str) -> DisplayPage {
    let mut list = paint_at(200.0, &[view(&format!("{BOX} {classes}"), &[])]);
    assert_eq!(list.pages.len(), 1);
    list.pages.remove(0)
}

/// Left, top, right and bottom edge of a path.
fn edges(path: &VectorPath) -> [f32; 4] {
    let area = crate::output::vector_path(path)
        .expect("a path")
        .bounding_box();
    [area.x0, area.y0, area.x1, area.y1].map(|value| (value * 100.0).round() as f32 / 100.0)
}

/// What a page draws, one word per item: `[` and `]` around a clip with its
/// edges, `soft` for a blurred shadow, `ring` for a shape with a hole, `fill`
/// for one without, each with the red channel of its color and its edges.
fn drawn(page: &DisplayPage) -> Vec<String> {
    let describe = |name: &str, red: f32, [left, top, right, bottom]: [f32; 4]| {
        let red = (red * 255.0).round() as u8;
        format!("{name} #{red:02x} {left},{top} {right},{bottom}")
    };
    page.items
        .iter()
        .map(|item| match item {
            DisplayItem::PushClip(clip) => {
                let [left, top, right, bottom] = edges(clip);
                format!("[ {left},{top} {right},{bottom}")
            }
            DisplayItem::PopClip => "]".to_owned(),
            DisplayItem::Rect(rect) => describe(
                "fill",
                rect.fill.r,
                [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height],
            ),
            DisplayItem::Path(path) => {
                let is_ring = path.rule == FillRule::EvenOdd;
                let name = if is_ring { "ring" } else { "fill" };
                describe(name, path.fill.r, edges(&path.path))
            }
            DisplayItem::Shadow(shadow) => {
                let name = if shadow.inset { "inset" } else { "soft" };
                describe(name, shadow.fill.r, casts(shadow))
            }
            _ => panic!("unexpected item"),
        })
        .collect()
}

/// The edges on the page of the shape that casts a soft shadow.
fn casts(shadow: &ShadowItem) -> [f32; 4] {
    let ShadowItem { x, y, shape, .. } = shadow;
    [*x, *y, x + shape.width, y + shape.height]
}

fn soft(page: &DisplayPage) -> Vec<&ShadowItem> {
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Shadow(shadow) => Some(shadow.as_ref()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_soft_shadow_has_the_shape_of_the_box() {
    let page = paint("rounded-[6pt] shadow-[2pt_3pt_8pt_1pt_#100000]");
    let [shadow] = soft(&page)[..] else {
        panic!("one shadow");
    };
    assert_eq!(casts(shadow), [21.0, 22.0, 103.0, 64.0]);
    // Half of the blur, and corners around those of the box.
    assert_eq!(shadow.shape.deviation, 4.0);
    assert_eq!(shadow.shape.radii, [(7.0, 7.0); 4]);
    // It is visible up to three deviations, but not in the box.
    assert_eq!(shadow.bounds, [-12.0, -12.0, 94.0, 54.0]);
    let contours = shadow.area.segments.iter();
    let starts = contours.filter(|segment| matches!(segment, crate::display::Segment::MoveTo(..)));
    assert_eq!(starts.count(), 2);
}

#[test]
fn outer_shadows_are_below_the_background_and_inset_ones_above_it() {
    let page = paint(
        "border-[2pt] border-[#400000] bg-[#200000] shadow-[0_0_4pt_#100000,0_4pt_4pt_#110000] inset-shadow-[0_0_4pt_#300000]",
    );
    let drawn = drawn(&page);
    let words: Vec<&str> = drawn
        .iter()
        .map(|item| &item[..item.len().min(9)])
        .collect();
    // The first shadow of the value is the topmost one.
    assert_eq!(
        words[..4],
        ["soft #11 ", "soft #10 ", "fill #20 ", "inset #30"]
    );
    assert!(
        words[4..].iter().all(|word| word.contains("#40")),
        "{words:?}"
    );
    // Inset shadows start at the padding box.
    assert_eq!(casts(soft(&page)[2]), [22.0, 22.0, 98.0, 58.0]);
}

#[test]
fn shadows_go_on_below_an_opaque_background() {
    let has_hole = |classes: &str| {
        let page = paint(&format!("shadow-[0_0_4pt] {classes}"));
        let segments = &soft(&page)[0].area.segments;
        let moves = segments
            .iter()
            .filter(|segment| matches!(segment, crate::display::Segment::MoveTo(..)));
        moves.count() == 2
    };
    assert!(has_hole(""));
    assert!(has_hole("bg-[#ffffff80]"));
    assert!(has_hole("bg-linear-to-r from-red-500 to-transparent"));
    assert!(!has_hole("bg-white"));
    assert!(!has_hole("bg-linear-to-r from-red-500 to-blue-500"));
}

#[test]
fn rings_and_sharp_shadows_are_plain_shapes() {
    assert_eq!(
        drawn(&paint("ring-[3pt] ring-[#100000]")),
        ["ring #10 17,17 103,63"]
    );
    assert_eq!(
        drawn(&paint("inset-ring-[3pt] inset-ring-[#100000]")),
        ["ring #10 20,20 100,60"]
    );
    // A shadow that leaves the box on one side is clipped around the box.
    assert_eq!(
        drawn(&paint("shadow-[4pt_5pt_#100000]")),
        ["[ 19,19 105,66", "fill #10 24,25 104,65", "]"]
    );
    assert_eq!(
        drawn(&paint("shadow-[4pt_5pt_#100000] bg-[#200000]")),
        ["fill #10 24,25 104,65", "fill #20 20,20 100,60"]
    );
    assert_eq!(
        drawn(&paint("inset-shadow-[4pt_5pt_#100000]")),
        ["[ 20,20 100,60", "ring #10 19,19 105,66", "]"]
    );
}

#[test]
fn shadows_without_a_shape() {
    // The spread leaves nothing of the box.
    assert!(paint("shadow-[0_0_4pt_-30pt_black]").items.is_empty());
    assert!(paint("shadow-[0_0_-30pt_black]").items.is_empty());
    assert!(paint("shadow-none ring-0").items.is_empty());
    // An inset one fills all of it.
    assert_eq!(
        drawn(&paint("inset-shadow-[0_0_4pt_30pt_#100000]")),
        ["fill #10 20,20 100,60"]
    );
}

#[test]
fn spread_leaves_square_corners_square() {
    let radii = |classes: &str| soft(&paint(classes))[0].shape.radii[0];
    assert_eq!(radii("shadow-[0_0_4pt_8pt]"), (0.0, 0.0));
    // A small radius grows less than a large one.
    let (small, _) = radii("rounded-[1pt] shadow-[0_0_4pt_8pt]");
    assert!(small > 1.0 && small < 5.0, "{small}");
    assert_eq!(radii("rounded-[10pt] shadow-[0_0_4pt_8pt]"), (18.0, 18.0));
    assert_eq!(radii("rounded-[10pt] shadow-[0_0_4pt_-4pt]"), (6.0, 6.0));
}

#[test]
fn equal_boxes_cast_equal_shapes_at_every_place() {
    let card = view(
        "mb-[3.3pt] ml-[0.7pt] h-[21.3pt] w-[70.1pt] rounded-[5pt] shadow-[0_1.7pt_4pt_#100000]",
        &[],
    );
    let list = paint_at(400.0, &vec![card; 12]);
    let shadows = soft(&list.pages[0]);
    assert_eq!(shadows.len(), 12);
    assert!(
        shadows
            .iter()
            .all(|shadow| shadow.shape == shadows[0].shape)
    );
}

#[test]
fn a_box_on_two_pages_has_no_edge_at_the_break() {
    let lines = view("h-[60pt]", &[]);
    let list = paint_at(
        100.0,
        &[view(
            "mx-[20pt] mt-[20pt] rounded-[6pt] shadow-[0_0_8pt_#100000] inset-ring-[2pt] inset-ring-[#200000]",
            &vec![lines; 2],
        )],
    );
    assert_eq!(list.pages.len(), 2);
    let [first, second] = [0, 1].map(|page| drawn(&list.pages[page]));
    // The clips end at the break and leave room for the shadow elsewhere;
    // the shapes go on behind the break.
    assert_eq!(
        first,
        [
            "[ 7,7 193,100",
            "soft #10 20,20 180,113",
            "]",
            "[ 17,17 183,100",
            "ring #20 20,20 180,103",
            "]"
        ]
    );
    assert_eq!(
        second,
        [
            "[ 7,0 193,73",
            "soft #10 20,-13 180,60",
            "]",
            "[ 17,0 183,63",
            "ring #20 20,-3 180,60",
            "]"
        ]
    );
}

#[test]
fn shadows_do_not_change_the_layout() {
    let document = |classes: &str| {
        let card = view(&format!("h-[30pt] p-[4pt] {classes}"), &[]);
        let row = view(
            "flex gap-[4pt]",
            &vec![view(&format!("w-[40pt] {classes}"), &[card]); 2],
        );
        paint_at(100.0, &vec![row; 5])
    };
    let places = |list: &DisplayList| -> Vec<Vec<[f32; 4]>> {
        let backgrounds = |page: &DisplayPage| {
            page.items
                .iter()
                .filter_map(|item| match item {
                    DisplayItem::Rect(rect) if rect.fill.r > 0.5 => {
                        Some([rect.x, rect.y, rect.width, rect.height])
                    }
                    _ => None,
                })
                .collect()
        };
        list.pages.iter().map(backgrounds).collect()
    };
    let plain = document("bg-white");
    assert!(plain.pages.len() > 1);
    let shadows = document("bg-white shadow-[0_20pt_40pt_10pt] ring-[8pt] inset-shadow-sm");
    assert_eq!(places(&shadows), places(&plain));
}
