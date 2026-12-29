//! Images behind boxes: their size, position and repetition as in CSS, the
//! area they are placed in and cut to, and the pages and table parts that
//! have one.

use super::{Laid, try_lay_out_with_assets};
use crate::display::{DisplayItem, DisplayPage, ImageItem};
use crate::limits::Limits;

/// 30 × 15 pt.
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20"/></svg>"#;

fn lay_out(page: &str, children: &str) -> Laid {
    lay_out_with(SVG, page, children)
}

fn lay_out_with(svg: &str, page: &str, children: &str) -> Laid {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":100}},{page}"children":[{children}]}}]}}"#
    );
    try_lay_out_with_assets(&json, vec![svg.into()], &Limits::default())
        .unwrap_or_else(|error| panic!("layout failed: {error}"))
}

fn view(class: &str, children: &str) -> String {
    format!(r#"{{"t":"view","background":0,"className":"{class}","children":[{children}]}}"#)
}

/// What a page draws of its background images.
#[derive(Debug, PartialEq)]
struct Drawn {
    /// Left, top, width and height of the first image.
    first: [f32; 4],
    /// Where it is cut, or what the images cover if there are more.
    area: Option<[f32; 4]>,
    /// The distance to the next images, if there are any.
    step: Option<[f32; 2]>,
}

fn drawn(page: &DisplayPage) -> Vec<Drawn> {
    let place = |image: &ImageItem| [image.x, image.y, image.width, image.height];
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Image(image) => Some(Drawn {
                first: place(image),
                area: image
                    .clip
                    .as_ref()
                    .map(|clip| [clip.x, clip.y, clip.width, clip.height]),
                step: None,
            }),
            DisplayItem::Tiles(tiles) => {
                let area = &tiles.area;
                Some(Drawn {
                    first: place(&tiles.image),
                    area: Some([area.x, area.y, area.width, area.height]),
                    step: Some(tiles.step),
                })
            }
            _ => None,
        })
        .collect()
}

/// The background of a box of 100 × 50 pt at the top left of the page.
fn boxed(class: &str) -> Drawn {
    boxed_with(SVG, class)
}

fn boxed_with(svg: &str, class: &str) -> Drawn {
    let children = view(&format!("w-[100pt] h-[50pt] {class}"), "");
    let mut laid = lay_out_with(svg, "", &children);
    let mut found = drawn(&laid.display().pages[0]);
    assert_eq!(found.len(), 1, "{class}");
    found.remove(0)
}

fn assert_near(actual: &[f32], expected: &[f32], class: &str) {
    let is_near = actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.01);
    assert!(is_near, "{class}: expected {expected:?}, got {actual:?}");
}

fn assert_tiled(class: &str, first: [f32; 4], step: [f32; 2]) {
    let found = boxed(class);
    assert_near(&found.first, &first, class);
    assert_near(&found.step.expect("several images"), &step, class);
    assert_near(&found.area.expect("area"), &[0.0, 0.0, 100.0, 50.0], class);
}

fn assert_single(class: &str, first: [f32; 4], clip: Option<[f32; 4]>) {
    let found = boxed(class);
    assert_near(&found.first, &first, class);
    assert_eq!(found.step, None, "{class}");
    match (found.area, clip) {
        (Some(area), Some(clip)) => assert_near(&area, &clip, class),
        (area, clip) => assert_eq!(area, clip, "{class}"),
    }
}

#[test]
fn an_image_is_repeated_from_the_corner_in_its_natural_size() {
    assert_tiled("", [0.0, 0.0, 30.0, 15.0], [30.0, 15.0]);
    assert_tiled(
        "bg-auto bg-repeat bg-top-left",
        [0.0, 0.0, 30.0, 15.0],
        [30.0, 15.0],
    );
}

#[test]
fn the_size_follows_the_box_or_the_image() {
    // The box has the ratio of the image.
    assert_single("bg-cover", [0.0, 0.0, 100.0, 50.0], None);
    assert_single("bg-contain", [0.0, 0.0, 100.0, 50.0], None);
    assert_single(
        "h-[80pt] bg-cover bg-center",
        [-30.0, 0.0, 160.0, 80.0],
        Some([0.0, 0.0, 100.0, 80.0]),
    );
    assert_single(
        "h-[80pt] bg-contain bg-no-repeat",
        [0.0, 0.0, 100.0, 50.0],
        None,
    );
    let sizes = [
        ("bg-size-[50%]", [50.0, 25.0]),
        ("bg-size-[auto_10pt]", [20.0, 10.0]),
        ("bg-[length:40pt_auto]", [40.0, 20.0]),
        ("bg-size-[25%_100%]", [25.0, 50.0]),
        ("text-[10pt] bg-size-[2em]", [20.0, 10.0]),
        ("bg-size-[auto]", [30.0, 15.0]),
    ];
    for (class, [width, height]) in sizes {
        let class = format!("{class} bg-no-repeat");
        assert_single(&class, [0.0, 0.0, width, height], None);
    }
}

#[test]
fn a_position_shares_the_free_space() {
    let places = [
        ("bg-center", [35.0, 17.5]),
        ("bg-top", [35.0, 0.0]),
        ("bg-right", [70.0, 17.5]),
        ("bg-bottom-right", [70.0, 35.0]),
        ("bg-left-bottom", [0.0, 35.0]),
        ("bg-position-[right_10pt_bottom_5pt]", [60.0, 30.0]),
        ("bg-position-[top_right_10pt]", [60.0, 0.0]),
        ("bg-position-[center_bottom_5pt]", [35.0, 30.0]),
        ("bg-position-[left_5pt_bottom]", [5.0, 35.0]),
        ("bg-[position:25%_100%]", [17.5, 35.0]),
        ("bg-[center_5pt]", [35.0, 5.0]),
    ];
    for (class, [x, y]) in places {
        let class = format!("{class} bg-no-repeat");
        assert_single(&class, [x, y, 30.0, 15.0], None);
    }
    // Other images surround the placed one.
    assert_tiled("bg-center", [-25.0, -12.5, 30.0, 15.0], [30.0, 15.0]);
}

#[test]
fn an_image_can_be_repeated_on_one_axis() {
    let row = boxed("bg-repeat-x bg-bottom");
    assert_near(&row.first, &[-25.0, 35.0, 30.0, 15.0], "row");
    assert_near(
        &row.area.expect("area"),
        &[0.0, 35.0, 100.0, 15.0],
        "row area",
    );
    let column = boxed("bg-repeat-y bg-right");
    assert_near(&column.first, &[70.0, -12.5, 30.0, 15.0], "column");
    assert_near(
        &column.area.expect("area"),
        &[70.0, 0.0, 30.0, 50.0],
        "column area",
    );
    // A gap keeps the smoothed edges of a single image clean.
    assert!(row.step.expect("a row")[1] > 15.0);
    assert!(column.step.expect("a column")[0] > 30.0);
}

#[test]
fn whole_images_get_another_size_or_space() {
    // 100 / 30 rounds to 3 and 50 / 15 to 3.
    let round = [100.0 / 3.0, 50.0 / 3.0];
    assert_tiled("bg-repeat-round", [0.0, 0.0, round[0], round[1]], round);
    // Three images leave 10 pt and 5 pt.
    assert_tiled(
        "bg-repeat-space bg-center",
        [0.0, 0.0, 30.0, 15.0],
        [35.0, 17.5],
    );
    // One that fits only once keeps its position.
    assert_single(
        "bg-repeat-space bg-size-[60pt_30pt] bg-right",
        [40.0, 10.0, 60.0, 30.0],
        None,
    );
}

#[test]
fn a_drawing_keeps_the_ratio_of_its_view_box() {
    // 30 × 15 pt.
    let svg = |attributes: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" {attributes}><rect width="40" height="20"/></svg>"#
        )
    };
    let single = "bg-no-repeat bg-size-[40pt_40pt]";
    for (attributes, expected, clip) in [
        ("", [0.0, 0.0, 40.0, 40.0], None),
        (r#"viewBox="0 0 40 20""#, [0.0, 10.0, 40.0, 20.0], None),
        (
            r#"viewBox="0 0 40 20" preserveAspectRatio="none""#,
            [0.0, 0.0, 40.0, 40.0],
            None,
        ),
        (
            r#"viewBox="0 0 40 20" preserveAspectRatio="xMidYMax meet""#,
            [0.0, 20.0, 40.0, 20.0],
            None,
        ),
        (
            r#"viewBox="0 0 40 20" preserveAspectRatio="xMinYMin slice""#,
            [0.0, 0.0, 80.0, 40.0],
            Some([0.0, 0.0, 40.0, 40.0]),
        ),
    ] {
        let svg = svg(attributes);
        for rounded in ["", "rounded-[5pt]"] {
            let found = boxed_with(&svg, &format!("{single} {rounded}"));
            assert_near(&found.first, &expected, attributes);
            assert_eq!(found.area, clip, "{attributes}");
        }
        // Each repeated image has the drawing in the same place.
        let found = boxed_with(&svg, "bg-size-[40pt_40pt]");
        assert_near(&found.first, &expected, attributes);
        assert_near(&found.step.expect("several"), &[40.0, 40.0], attributes);
    }
}

#[test]
fn a_size_of_another_ratio_does_not_shrink_the_drawing() {
    // The drawing of 40 × 20 fills the middle of 30 × 30 pt.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 20"><rect width="40" height="20"/></svg>"#;
    let found = boxed_with(svg, "bg-no-repeat bg-size-[80pt_40pt]");
    assert_near(&found.first, &[0.0, -20.0, 80.0, 80.0], "twice as wide");
    assert_near(
        &found.area.expect("a clip"),
        &[0.0, 0.0, 80.0, 40.0],
        "twice as wide",
    );
}

#[test]
fn a_drawing_without_a_size_is_as_large_as_fits() {
    for attributes in ["", r#"width="100%" height="100%""#] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" {attributes}><rect width="24" height="24"/></svg>"#
        );
        let found = boxed_with(&svg, "");
        assert_near(&found.first, &[0.0, 0.0, 50.0, 50.0], attributes);
        assert_near(&found.step.expect("two"), &[50.0, 51.0], attributes);
        let found = boxed_with(&svg, "bg-no-repeat bg-center bg-size-[10pt]");
        assert_near(&found.first, &[45.0, 20.0, 10.0, 10.0], attributes);
    }
    // One side is enough for a size.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20"><rect width="24" height="24"/></svg>"#;
    assert_near(&boxed_with(svg, "").first, &[0.0, 0.0, 15.0, 15.0], "width");
}

#[test]
fn a_size_can_be_the_rest_of_the_box() {
    assert_single(
        "bg-no-repeat bg-size-[calc(100%-20pt)_auto]",
        [0.0, 0.0, 80.0, 40.0],
        None,
    );
    let mut laid = lay_out("", &view("w-[10pt] h-[50pt] bg-size-[calc(100%-20pt)]", ""));
    assert_eq!(drawn(&laid.display().pages[0]), []);
}

#[test]
fn images_that_cannot_be_seen_are_left_out() {
    for class in [
        "bg-size-[0]",
        "bg-no-repeat bg-position-[200pt_0]",
        "invisible",
        "h-0",
        "h-0 bg-no-repeat bg-center",
        "w-0 bg-no-repeat bg-cover bg-center",
    ] {
        let mut laid = lay_out("", &view(&format!("w-[100pt] h-[50pt] {class}"), ""));
        assert_eq!(drawn(&laid.display().pages[0]), [], "{class}");
    }
    // Tiny images still end.
    let tiny = boxed("bg-size-[0.0001pt]");
    assert!(tiny.step.expect("several images")[0] >= 0.1);
}

#[test]
fn an_image_starts_inside_the_borders_and_continues_below_them() {
    let found = boxed("border-[10pt] border-black/50");
    assert_near(&found.first, &[-20.0, -5.0, 30.0, 15.0], "border");
    assert_near(
        &found.area.expect("area"),
        &[0.0, 0.0, 100.0, 50.0],
        "border",
    );
    assert_single(
        "border-[10pt] bg-no-repeat bg-bottom-right",
        [60.0, 25.0, 30.0, 15.0],
        None,
    );
}

#[test]
fn round_corners_cut_the_image() {
    let mut laid = lay_out(
        "",
        &view("w-[100pt] h-[50pt] rounded-[10pt] bg-cover bg-red-500", ""),
    );
    let page = &laid.display().pages[0];
    let names: Vec<_> = page
        .items
        .iter()
        .map(|item| match item {
            DisplayItem::Path(_) => "color",
            DisplayItem::PushClip(_) => "clip",
            DisplayItem::Image(_) => "image",
            DisplayItem::PopClip => "end",
            _ => "other",
        })
        .collect();
    assert_eq!(names, ["color", "clip", "image", "end"]);
}

#[test]
fn a_split_box_shows_the_right_part_on_every_page() {
    let child = r#"{"t":"view","className":"h-[60pt]"}"#;
    let class = "w-[100pt] bg-no-repeat bg-size-[100%_100%]";
    let mut laid = lay_out("", &view(class, &[child; 4].join(",")));
    let display = laid.display();
    assert!(display.pages.len() > 2);
    let mut top = 0.0;
    let mut whole = None;
    for page in &display.pages {
        let found = drawn(page);
        let [_, y, _, height] = found[0].first;
        assert_near(&[y], &[-top], "start");
        assert_near(&[height], &[*whole.get_or_insert(height)], "height");
        top += found[0].area.expect("a part of the image")[3];
    }
    assert_near(&[top], &[whole.expect("pages")], "all parts");
}

#[test]
fn a_page_has_its_image_on_every_sheet() {
    let child = r#"{"t":"view","className":"h-[60pt]"}"#;
    let page = r#""background":0,"className":"p-[10pt] bg-cover","#;
    let mut laid = lay_out(page, &[child; 2].join(","));
    let display = laid.display();
    assert_eq!(display.pages.len(), 2);
    for page in &display.pages {
        let found = drawn(page);
        assert_near(&found[0].first, &[0.0, 0.0, 200.0, 100.0], "sheet");
        assert_eq!(found[0].area, None);
    }
}

#[test]
fn rows_and_cells_have_images() {
    let cell = |background: &str| {
        format!(r#"{{"t":"cell",{background}"children":[{{"t":"view","className":"h-[20pt]"}}]}}"#)
    };
    let row = format!(
        r#"{{"t":"row","background":0,"className":"bg-cover","children":[{},{}]}}"#,
        cell(""),
        cell(r#""background":0,"className":"bg-no-repeat bg-center","#),
    );
    let table = format!(
        r#"{{"t":"table","columns":[{{"width":100}},{{"width":100}}],"children":[{row}]}}"#
    );
    let mut laid = lay_out("", &table);
    let found = drawn(&laid.display().pages[0]);
    assert_eq!(found.len(), 2);
    assert_near(&found[0].first, &[0.0, 0.0, 200.0, 100.0], "row");
    assert_near(
        &found[0].area.expect("cut"),
        &[0.0, 0.0, 200.0, 20.0],
        "row",
    );
    let [x, _, width, _] = found[1].first;
    assert_near(&[x, width], &[135.0, 30.0], "cell");
}

#[test]
fn boxes_of_one_style_have_their_own_images() {
    let class = "w-[100pt] h-[20pt] bg-cover";
    let plain = format!(r#"{{"t":"view","className":"{class}"}}"#);
    let mut laid = lay_out("", &[plain.clone(), view(class, ""), plain].join(","));
    let found = drawn(&laid.display().pages[0]);
    assert_eq!(found.len(), 1);
    assert_near(
        &found[0].area.expect("cut"),
        &[0.0, 20.0, 100.0, 20.0],
        "second",
    );
}

#[test]
fn errors_name_the_background() {
    let json = |asset: u32| {
        format!(
            r#"{{"v":1,"pages":[{{"children":[{{"t":"view","children":[{{"t":"view","background":{asset}}}]}}]}}]}}"#
        )
    };
    let error = |asset, bytes: &str| {
        let result = try_lay_out_with_assets(&json(asset), vec![bytes.into()], &Limits::default());
        result.err().expect("an error")
    };
    let path = "pages[0].children[0].children[0].background";
    for (asset, bytes) in [(1, SVG), (0, "no image"), (0, "<svg")] {
        let found = error(asset, bytes);
        assert_eq!(found.path(), Some(path), "{bytes}: {found}");
    }
}
