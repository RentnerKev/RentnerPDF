use kurbo::{
    Affine, BezPath, Cap, Circle, CubicBez, ParamCurve, PathEl, PathSeg, Point, Rect, Shape,
    Stroke, StrokeOpts, Triangle, stroke,
};

#[test]
fn pdf_transforms_compose_in_application_order() {
    let move_by = Affine::translate((6.0, -4.0));
    let shear_and_flip = Affine::new([2.0, 0.0, 1.0, -3.0, 0.0, 0.0]);
    let transform = move_by * shear_and_flip;
    let point = Point::new(1.0, 4.0);
    assert_eq!(transform * point, Point::new(12.0, -16.0));
    assert!((transform.inverse() * (transform * point)).distance(point) < 1e-12);
    assert_eq!(
        transform.transform_rect_bbox(Rect::new(0.0, 0.0, 2.0, 4.0)),
        Rect::new(6.0, -16.0, 14.0, -4.0)
    );
}

#[test]
fn path_bounds_use_curve_extrema_and_ignore_empty_subpaths() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.quad_to((5.0, 8.0), (10.0, 0.0));
    path.curve_to((12.0, -4.0), (18.0, -4.0), (20.0, 0.0));
    path.close_path();
    path.move_to((-100.0, 0.0));
    assert_eq!(path.bounding_box(), Rect::new(0.0, -3.0, 20.0, 4.0));
    assert_eq!(path.control_box(), Rect::new(-100.0, -4.0, 20.0, 8.0));
    assert_eq!(path.segments().count(), 3);
    assert!(matches!(path.segments().last(), Some(PathSeg::Line(line)) if line.p1 == Point::ZERO));
}

#[test]
fn cubic_bounds_find_both_stationary_points_of_an_s_curve() {
    let cubic = CubicBez::new((0.0, 0.0), (1.0, 9.0), (2.0, -9.0), (3.0, 0.0));
    let y = 1.5 * 3.0_f64.sqrt();
    let bounds = cubic.bounding_box();
    assert!((bounds.y0 + y).abs() < 1e-12);
    assert!((bounds.y1 - y).abs() < 1e-12);
}

#[test]
fn cubic_to_quadratic_preserves_font_outline_endpoints_and_accuracy() {
    let cubic = CubicBez::new((5.0, 2.0), (100.0, 500.0), (-200.0, 200.0), (400.0, -300.0));
    let mut last = cubic.p0;
    for (start, end, quad) in cubic.to_quads(0.025) {
        assert_eq!(quad.p0, last);
        for sample in 0..=32 {
            let t = f64::from(sample) / 32.0;
            let position = start + (end - start) * t;
            assert!(quad.eval(t).distance(cubic.eval(position)) < 0.025);
        }
        last = quad.p2;
    }
    assert_eq!(last, cubic.p3);
}

#[test]
fn large_circle_stays_within_the_requested_path_tolerance() {
    let circle = Circle::new((12.0, -3.0), 50_000.0);
    let path = circle.to_path(0.01);
    let first = Point::new(50_012.0, -3.0);
    assert_eq!(path.elements().first(), Some(&PathEl::MoveTo(first)));
    assert_eq!(path.elements().last(), Some(&PathEl::ClosePath));
    for element in path.segments() {
        let PathSeg::Cubic(segment) = element else {
            assert!(matches!(element, PathSeg::Cubic(_)));
            return;
        };
        for sample in 0..=16 {
            let point = segment.eval(f64::from(sample) / 16.0);
            assert!((point.distance(circle.center) - circle.radius).abs() < 0.01);
        }
    }
}

#[test]
fn triangle_winding_preserves_the_orientation_of_mesh_faces() {
    let a = Point::new(0.0, 0.0);
    let b = Point::new(3.0, 0.0);
    let c = Point::new(0.0, 3.0);
    let inside = Point::new(0.5, 0.5);
    assert_eq!(Triangle::new(a, b, c).winding(inside), 1);
    assert_eq!(Triangle::new(a, c, b).winding(inside), -1);
    assert_eq!(Triangle::new(a, b, c).winding(Point::new(2.0, 2.0)), 0);
}

#[test]
fn stroke_uses_pdf_caps_and_repeats_an_odd_dash_pattern() {
    let mut path = BezPath::new();
    path.move_to((100.0, 100.0));
    path.line_to((110.0, 100.0));
    let opts = StrokeOpts::default();
    let butt = Stroke::new(2.0).with_caps(Cap::Butt);
    let dash = stroke(&path, &butt.with_dashes(-4.0, [2.0]), &opts, 0.01);
    let starts = dash
        .iter()
        .filter(|element| matches!(element, PathEl::MoveTo(_)));
    assert_eq!(starts.count(), 3);
    assert_eq!(dash.bounding_box(), Rect::new(100.0, 99.0, 110.0, 101.0));

    let square = Stroke::new(2.0).with_caps(Cap::Square);
    let outline = stroke(&path, &square, &opts, 0.01);
    assert_eq!(outline.bounding_box(), Rect::new(99.0, 99.0, 111.0, 101.0));
}

#[cfg(feature = "raster-test")]
#[test]
fn raster_reference_scope_keeps_the_pdf_stroker_active() {
    use kurbo::{StrokeCtx, stroke_with, with_raster_stroker};

    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((10.0, 0.0));
    let style = Stroke::new(1.0);
    let opts = StrokeOpts::default();
    let mut ctx = StrokeCtx::default();
    with_raster_stroker(
        |_, _, _| BezPath::new(),
        || {
            stroke_with(&path, &style, &opts, 0.01, &mut ctx);
            assert!(ctx.output().is_empty());
            assert!(!stroke(&path, &style, &opts, 0.01).is_empty());
        },
    );
    stroke_with(&path, &style, &opts, 0.01, &mut ctx);
    assert!(!ctx.output().is_empty());
}
