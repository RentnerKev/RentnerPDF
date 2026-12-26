//! Box shapes (colocated, see 08 – Testing): radii resolution and fitting,
//! fragment and inner radii, dash and dot patterns, and the display items
//! of each border style. How shapes reach the page is tested in
//! `layout::tests::paint` and the `print-utilities` corpus document.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use super::{BorderLine, Borders, Bounds, DOT, Radii, dashes, dots, reversed, rounded_path};
use crate::display::{DisplayItem, Fill, FillRule, LineCap, Segment};
use crate::style::Length;

const BOX: Bounds = Bounds {
    x: 10.0,
    y: 20.0,
    width: 100.0,
    height: 40.0,
};

const BLACK: Fill = Fill {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    opacity: 1.0,
};

const RED: Fill = Fill {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    opacity: 1.0,
};

fn assert_radii(actual: Radii, expected: [(f32, f32); 4]) {
    for (actual, expected) in actual.0.iter().zip(expected) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-4 && (actual.1 - expected.1).abs() < 1e-4,
            "{actual:?} != {expected:?}"
        );
    }
}

fn borders(line: BorderLine, widths: [f32; 4], radii: Radii) -> Vec<DisplayItem> {
    let mut items = Vec::new();
    Borders {
        bounds: BOX,
        widths,
        colors: [Some(BLACK); 4],
        line,
        radii,
    }
    .paint(&mut items);
    items
}

/// A short name per item, to compare item sequences.
fn kinds(items: &[DisplayItem]) -> Vec<&'static str> {
    items
        .iter()
        .map(|item| match item {
            DisplayItem::Rect(_) => "rect",
            DisplayItem::Path(path) if path.rule == FillRule::EvenOdd => "ring",
            DisplayItem::Path(_) => "path",
            DisplayItem::Stroke(_) => "stroke",
            DisplayItem::PushClip(_) => "clip",
            DisplayItem::PopClip => "end clip",
            DisplayItem::PushOpacity(_) => "opacity",
            DisplayItem::PopOpacity => "end opacity",
            _ => "other",
        })
        .collect()
}

#[test]
fn percentages_resolve_per_axis_and_large_radii_shrink_together() {
    let half = Radii::resolve(&[Length::percent(50.0); 4], 100.0, 40.0, 12.0);
    assert_radii(half, [(50.0, 20.0); 4]);
    // 30 + 30 > 40: every radius shrinks by 40 / 60.
    let large = Radii::resolve(&[Length::pt(30.0); 4], 100.0, 40.0, 12.0);
    assert_radii(large, [(20.0, 20.0); 4]);
    // `rounded-full`: a pill whose ends are half circles.
    let full = Radii::resolve(&[Length::pt(f32::INFINITY); 4], 100.0, 40.0, 12.0);
    assert_radii(full, [(20.0, 20.0); 4]);
    let em = Radii::resolve(
        &[Length::em(0.5), Length::ZERO, Length::ZERO, Length::ZERO],
        100.0,
        40.0,
        12.0,
    );
    assert_radii(em, [(6.0, 6.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)]);
    assert!(Radii::resolve(&[Length::pt(-4.0); 4], 100.0, 40.0, 12.0).is_zero());
}

#[test]
fn fragments_keep_their_own_corners_and_inner_edges_lose_the_border() {
    let radii = Radii([(8.0, 8.0); 4]);
    assert_radii(
        radii.slice(true, false),
        [(8.0, 8.0), (8.0, 8.0), (0.0, 0.0), (0.0, 0.0)],
    );
    assert_radii(
        radii.slice(false, true),
        [(0.0, 0.0), (0.0, 0.0), (8.0, 8.0), (8.0, 8.0)],
    );
    assert!(radii.slice(false, false).is_zero());
    // A 2pt top and 10pt left border: the top-left inner corner is
    // elliptical, a border wider than the radius squares it.
    assert_radii(
        radii.inset([2.0, 1.0, 1.0, 10.0]),
        [(0.0, 0.0), (7.0, 6.0), (7.0, 7.0), (0.0, 0.0)],
    );
}

#[test]
fn rounded_outlines_are_closed_inside_the_box() {
    let path = rounded_path(BOX, &Radii([(10.0, 10.0); 4]));
    assert!(matches!(path.segments.first(), Some(Segment::MoveTo(..))));
    assert_eq!(path.segments.last(), Some(&Segment::Close));
    let curves = path
        .segments
        .iter()
        .filter(|segment| matches!(segment, Segment::CubicTo(..)))
        .count();
    assert!(curves >= 4, "one or more curves per corner");
    for segment in &path.segments {
        if let Segment::MoveTo(x, y) | Segment::LineTo(x, y) | Segment::CubicTo(.., x, y) = *segment
        {
            assert!((10.0..=110.0).contains(&x) && (20.0..=60.0).contains(&y));
        }
    }
}

#[test]
fn dashes_fit_the_side_with_a_dash_at_each_end() {
    // Below 3px: 3:2 dashes, 13 of them on 100pt.
    let (pattern, offset) = dashes(1.5, 100.0).expect("dashed");
    assert_eq!((pattern.len(), pattern[0], offset), (2, 4.5, 0.0));
    assert!((13.0 * 4.5 + 12.0 * pattern[1] - 100.0).abs() < 1e-3);
    assert!(pattern[1] >= 3.0, "at least the nominal gap");
    // From 3px: 2:1 dashes.
    let (pattern, _) = dashes(3.0, 100.0).expect("dashed");
    assert_eq!(pattern[0], 6.0);
    assert!((11.0 * 6.0 + 10.0 * pattern[1] - 100.0).abs() < 1e-3);
    // Room for one dash only: solid.
    assert_eq!(dashes(1.5, 5.0), None);
}

#[test]
fn dots_are_spaced_evenly_from_end_to_end() {
    let (pattern, offset) = dots(1.5, 30.0).expect("dotted");
    assert_eq!(pattern[0], DOT);
    assert!((pattern[0] + pattern[1] - 3.0).abs() < 1e-5, "{pattern:?}");
    assert_eq!(offset, DOT / 2.0);
    let (pattern, _) = dots(1.5, 0.0).expect("dotted");
    assert!(pattern[1] > 0.0);
}

#[test]
fn each_line_style_paints_its_own_items() {
    let square = Radii::default();
    let rounded = Radii([(6.0, 6.0); 4]);
    // Square solid borders stay the rectangles they were before radii.
    assert_eq!(
        kinds(&borders(BorderLine::Solid, [1.0; 4], square)),
        ["rect"; 4]
    );
    assert_eq!(
        kinds(&borders(BorderLine::Solid, [1.0; 4], rounded)),
        ["ring"]
    );
    // Thin double borders are solid, from 3px they are two rings.
    assert_eq!(
        kinds(&borders(BorderLine::Double, [1.5; 4], square)),
        ["rect"; 4]
    );
    assert_eq!(
        kinds(&borders(BorderLine::Double, [3.0; 4], square)),
        ["ring", "ring"]
    );
    let dashed = borders(BorderLine::Dashed, [1.0; 4], square);
    assert_eq!(kinds(&dashed), ["stroke"; 4]);
    assert!(dashed.iter().all(|item| matches!(
        item,
        DisplayItem::Stroke(stroke) if stroke.cap == LineCap::Butt && stroke.dash.is_some()
    )));
    let dotted = borders(BorderLine::Dotted, [1.0, 0.0, 1.0, 0.0], rounded);
    assert_eq!(kinds(&dotted), ["clip", "stroke", "stroke", "end clip"]);
    assert!(dotted.iter().all(|item| match item {
        DisplayItem::Stroke(stroke) => stroke.cap == LineCap::Round,
        _ => true,
    }));
}

#[test]
fn a_ring_with_an_open_side_has_edges_that_cancel_out() {
    let radii = Radii([(6.0, 4.0), (0.0, 0.0), (5.0, 5.0), (9.0, 3.0)]);
    // Without a width at the bottom, the edges coincide there.
    for line in [BorderLine::Solid, BorderLine::Double] {
        let items = borders(line, [6.0, 6.0, 0.0, 6.0], radii);
        for item in &items {
            let DisplayItem::Path(ring) = item else {
                panic!("a ring")
            };
            assert_eq!(ring.rule, FillRule::NonZero);
            // The first edge is clockwise, the second one is not.
            let areas: Vec<f32> = ring
                .path
                .segments
                .split_inclusive(|segment| *segment == Segment::Close)
                .map(signed_area)
                .collect();
            assert_eq!(areas.len(), 2);
            assert!(areas[0] > 0.0 && areas[1] < 0.0, "{areas:?}");
            assert!(areas[0] > -areas[1], "{areas:?}");
        }
    }
    let path = rounded_path(BOX, &radii).segments;
    assert_ne!(reversed(&path), path);
    assert_eq!(reversed(&reversed(&path)), path);
}

/// Twice the area of a subpath with straight lines between its points,
/// positive in clockwise direction (`y` downwards).
fn signed_area(subpath: &[Segment]) -> f32 {
    let points: Vec<(f32, f32)> = subpath
        .iter()
        .filter_map(|segment| match *segment {
            Segment::MoveTo(x, y)
            | Segment::LineTo(x, y)
            | Segment::QuadTo(.., x, y)
            | Segment::CubicTo(.., x, y) => Some((x, y)),
            Segment::Close => None,
        })
        .collect();
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(from, to)| from.0 * to.1 - to.0 * from.1)
        .sum()
}

/// Left, top, right and bottom of each closed outline of a ring.
fn outlines(item: &DisplayItem) -> Vec<[f32; 4]> {
    let DisplayItem::Path(path) = item else {
        panic!("a ring")
    };
    let mut outlines: Vec<[f32; 4]> = Vec::new();
    for segment in &path.path.segments {
        match *segment {
            Segment::MoveTo(x, y) => outlines.push([x, y, x, y]),
            Segment::LineTo(x, y) | Segment::QuadTo(.., x, y) | Segment::CubicTo(.., x, y) => {
                let outline = outlines.last_mut().expect("an outline");
                *outline = [
                    outline[0].min(x),
                    outline[1].min(y),
                    outline[2].max(x),
                    outline[3].max(y),
                ];
            }
            Segment::Close => {}
        }
    }
    outlines
}

#[test]
fn double_borders_keep_sides_thinner_than_3px_solid() {
    // 4px top and bottom, 1px left and right.
    let items = borders(BorderLine::Double, [3.0, 0.75, 3.0, 0.75], Radii::default());
    // The inner ring is open at the thin sides, where its edges cancel out.
    assert_eq!(kinds(&items), ["ring", "path"]);
    let (left, right) = (BOX.x, BOX.x + BOX.width);
    let (top, bottom) = (BOX.y, BOX.y + BOX.height);
    // The outer ring: the outer third of the wide sides, the whole width
    // of the thin ones.
    assert_eq!(
        outlines(&items[0]),
        [
            [left, top, right, bottom],
            [left + 0.75, top + 1.0, right - 0.75, bottom - 1.0]
        ]
    );
    // The inner ring: the inner third of the wide sides, nothing of the
    // thin ones.
    assert_eq!(
        outlines(&items[1]),
        [
            [left + 0.75, top + 2.0, right - 0.75, bottom - 2.0],
            [left + 0.75, top + 3.0, right - 0.75, bottom - 3.0]
        ]
    );
}

#[test]
fn rounded_sides_of_different_colors_are_clipped_apart() {
    let mut items = Vec::new();
    Borders {
        bounds: BOX,
        widths: [2.0; 4],
        colors: [Some(RED), Some(BLACK), Some(RED), None],
        line: BorderLine::Solid,
        radii: Radii([(6.0, 6.0); 4]),
    }
    .paint(&mut items);
    assert_eq!(
        kinds(&items),
        [
            "clip", "ring", "end clip", "clip", "ring", "end clip", "clip", "ring", "end clip"
        ]
    );
}
