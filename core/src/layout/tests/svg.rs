//! SVG nodes as replaced boxes: the natural size from `width`/`height` or
//! the `viewBox`, and the placement by `preserveAspectRatio` unless
//! `object-fit` or `object-position` say otherwise.

use super::try_lay_out_with_assets;
use crate::display::{DisplayItem, Segment};
use crate::limits::Limits;

/// The image item of a page 200 pt wide with one SVG node.
fn place(class: &str, svg: &str) -> (f32, f32, f32, f32, bool) {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":200}},"children":[{{"t":"svg","asset":0,"className":"{class}"}}]}}]}}"#
    );
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" {svg}><rect width="10" height="10"/></svg>"#
    );
    let mut laid = try_lay_out_with_assets(&json, vec![markup.into_bytes()], &Limits::default())
        .expect("layout");
    let display = laid.display();
    let page = display.pages.first().expect("one page");
    let Some(DisplayItem::Image(image)) = page.items.first() else {
        panic!("one image item");
    };
    (
        image.x,
        image.y,
        image.width,
        image.height,
        image.clip.is_some(),
    )
}

fn assert_place(actual: (f32, f32, f32, f32, bool), expected: (f32, f32, f32, f32, bool)) {
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(
        close(actual.0, expected.0)
            && close(actual.1, expected.1)
            && close(actual.2, expected.2)
            && close(actual.3, expected.3)
            && actual.4 == expected.4,
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn the_natural_size_is_one_css_pixel_per_user_unit() {
    assert_place(
        place("", r#"width="80" height="40""#),
        (0.0, 0.0, 60.0, 30.0, false),
    );
    // Without width and height, the viewBox gives the size.
    assert_place(
        place("", r#"viewBox="0 0 200 100""#),
        (0.0, 0.0, 150.0, 75.0, false),
    );
    // Units other than px convert at 96 dpi like CSS: 1in is 72 pt.
    assert_place(
        place("", r#"width="1in" height="0.5in""#),
        (0.0, 0.0, 72.0, 36.0, false),
    );
}

#[test]
fn one_given_size_keeps_the_aspect_ratio() {
    // w-40 is 160 px, 120 pt.
    assert_place(
        place("w-40", r#"viewBox="0 0 200 100""#),
        (0.0, 0.0, 120.0, 60.0, false),
    );
}

#[test]
fn a_box_of_another_ratio_follows_preserve_aspect_ratio() {
    // w-20 h-20: a 60 pt square for a 2:1 SVG.
    let svg = r#"viewBox="0 0 20 10""#;
    // The default `xMidYMid meet` contains and centers it.
    assert_place(place("w-20 h-20", svg), (0.0, 15.0, 60.0, 30.0, false));
    assert_place(
        place(
            "w-20 h-20",
            r#"viewBox="0 0 20 10" preserveAspectRatio="xMinYMax meet""#,
        ),
        (0.0, 30.0, 60.0, 30.0, false),
    );
    // `slice` covers the box and is clipped to it.
    assert_place(
        place(
            "w-20 h-20",
            r#"viewBox="0 0 20 10" preserveAspectRatio="xMaxYMid slice""#,
        ),
        (-60.0, 0.0, 120.0, 60.0, true),
    );
    // `none` stretches.
    assert_place(
        place(
            "w-20 h-20",
            r#"viewBox="0 0 20 10" preserveAspectRatio="none""#,
        ),
        (0.0, 0.0, 60.0, 60.0, false),
    );
    // Invalid values fall back to the default.
    assert_place(
        place(
            "w-20 h-20",
            r#"viewBox="0 0 20 10" preserveAspectRatio="middle""#,
        ),
        (0.0, 15.0, 60.0, 30.0, false),
    );
}

#[test]
fn object_fit_and_position_classes_win_over_preserve_aspect_ratio() {
    let svg = r#"viewBox="0 0 20 10" preserveAspectRatio="none""#;
    assert_place(
        place("w-20 h-20 object-cover", svg),
        (-30.0, 0.0, 120.0, 60.0, true),
    );
    assert_place(
        place("w-20 h-20 object-contain object-top", svg),
        (0.0, 0.0, 60.0, 30.0, false),
    );
    assert_place(
        place("w-20 h-20 object-fill", r#"viewBox="0 0 20 10""#),
        (0.0, 0.0, 60.0, 60.0, false),
    );
}

/// The items of a page 200 pt wide with one tinted SVG node of `class`.
fn tinted(class: &str, content: &str) -> Vec<DisplayItem> {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":200}},"children":[{{"t":"svg","asset":0,"tinted":true,"className":"{class}"}}]}}]}}"#
    );
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">{content}</svg>"#
    );
    let mut laid = try_lay_out_with_assets(&json, vec![markup.into_bytes()], &Limits::default())
        .expect("layout");
    let mut pages = laid.display().pages;
    pages.swap_remove(0).items
}

#[test]
fn a_tinted_path_has_the_text_color_and_the_size_of_its_box() {
    // The box is twice the natural size: 60 pt instead of 30 pt wide.
    let items = tinted(
        "w-[60pt] mt-[5pt] text-[#ff0000]/50",
        r#"<path d="M4 2h10v5z"/>"#,
    );
    let [DisplayItem::Path(path)] = items.as_slice() else {
        panic!("one path");
    };
    assert_eq!(
        path.path.segments,
        [
            Segment::MoveTo(6.0, 8.0),
            Segment::LineTo(21.0, 8.0),
            Segment::LineTo(21.0, 15.5),
            Segment::Close,
        ]
    );
    let fill = path.fill;
    assert_eq!((fill.r, fill.g, fill.b), (1.0, 0.0, 0.0));
    assert!((fill.opacity - 0.5).abs() < 0.01);
}

#[test]
fn a_tinted_path_is_clipped_like_an_image() {
    let items = tinted(
        "w-[30pt] h-[30pt] object-cover text-[#ff0000]",
        r#"<path d="M4 2h10v5z"/>"#,
    );
    assert!(matches!(
        items.as_slice(),
        [
            DisplayItem::PushClip(_),
            DisplayItem::Path(_),
            DisplayItem::PopClip
        ]
    ));
}

#[test]
fn a_tinted_path_stays_inside_its_drawing() {
    // The path is twice as wide as the drawing of 30 pt.
    let items = tinted("text-[#ff0000]", r#"<path fill="red" d="M0 0h80v20H0z"/>"#);
    let [
        DisplayItem::PushClip(clip),
        DisplayItem::Path(_),
        DisplayItem::PopClip,
    ] = items.as_slice()
    else {
        panic!("a clipped path");
    };
    assert_eq!(
        clip.segments,
        [
            Segment::MoveTo(0.0, 0.0),
            Segment::LineTo(30.0, 0.0),
            Segment::LineTo(30.0, 15.0),
            Segment::LineTo(0.0, 15.0),
            Segment::LineTo(0.0, 0.0),
            Segment::Close,
        ]
    );
    // One clip for the drawing and one for the box that it fills.
    let items = tinted(
        "w-[30pt] h-[30pt] object-cover text-[#ff0000]",
        r#"<path d="M0 0h80v20H0z"/>"#,
    );
    assert!(matches!(
        items.as_slice(),
        [
            DisplayItem::PushClip(_),
            DisplayItem::PushClip(_),
            DisplayItem::Path(_),
            DisplayItem::PopClip,
            DisplayItem::PopClip,
        ]
    ));
}

#[test]
fn black_text_paints_a_drawing_of_another_color() {
    for path in [
        r#"<path fill="red" d="M4 2h10v5z"/>"#,
        r#"<path fill-opacity="0.5" d="M4 2h10v5z"/>"#,
    ] {
        let items = tinted("", path);
        let [DisplayItem::Path(path)] = items.as_slice() else {
            panic!("one path");
        };
        let fill = path.fill;
        assert_eq!((fill.r, fill.g, fill.b, fill.opacity), (0.0, 0.0, 0.0, 1.0));
    }
}

#[test]
fn black_and_other_drawings_stay_images() {
    let path = r#"<path d="M4 2h10v5z"/>"#;
    let two = r#"<path d="M4 2h10v5z"/><path d="M4 2h10v5z"/>"#;
    let line = r#"<path d="M4 2h10v5z" stroke="blue"/>"#;
    for (class, content) in [
        ("", path),
        ("text-[#ff0000]", two),
        ("text-[#ff0000]", line),
    ] {
        assert!(matches!(
            tinted(class, content).as_slice(),
            [DisplayItem::Image(_)]
        ));
    }
}
