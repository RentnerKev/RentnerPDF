//! SVG nodes as replaced boxes: the natural size from `width`/`height` or
//! the `viewBox`, and the placement by `preserveAspectRatio` unless
//! `object-fit` or `object-position` say otherwise.

use super::super::paint::paint;
use super::try_lay_out_with_assets;
use crate::display::{DisplayItem, ImageItem};
use crate::limits::Limits;

/// The image item of a page 200 pt wide with one SVG node.
fn place(class: &str, svg: &str) -> (f32, f32, f32, f32, bool) {
    let json = format!(
        r#"{{"v":0,"pages":[{{"size":{{"width":200,"height":200}},"children":[{{"t":"svg","asset":0,"className":"{class}"}}]}}]}}"#
    );
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" {svg}><rect width="10" height="10"/></svg>"#
    );
    let laid = try_lay_out_with_assets(&json, vec![markup.into_bytes()], &Limits::default())
        .expect("layout");
    let display = paint(&laid.tree, &laid.pagination, &[]);
    let page = display.pages.first().expect("one page");
    let Some(DisplayItem::Image(ImageItem {
        x,
        y,
        width,
        height,
        clip,
        ..
    })) = page.items.first()
    else {
        panic!("one image item");
    };
    (*x, *y, *width, *height, clip.is_some())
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
