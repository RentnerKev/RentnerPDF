use super::super::{BezPath, PathEl, Point, Rect, Shape};
use super::{Cap, Join, Stroke, stroke};

/// A path flattened once into polylines, with every curve split into the given number of
/// chords: an independent reference for the centre line and the outline.
struct Flat(Vec<(Vec<Point>, bool)>);

/// Centre lines are flattened finely, outlines (whose curves are arcs of at most a quarter
/// turn) more coarsely.
const CENTRE_STEPS: usize = 256;
const OUTLINE_STEPS: usize = 24;

fn flat(path: &BezPath, steps: usize) -> Flat {
    Flat(polylines(path, steps))
}

fn polylines(path: &BezPath, steps: usize) -> Vec<(Vec<Point>, bool)> {
    let mut lines = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    let mut start = Point::ZERO;
    for element in path.iter() {
        match element {
            PathEl::MoveTo(point) => {
                if !current.is_empty() {
                    lines.push((std::mem::take(&mut current), false));
                }
                current.push(point);
                start = point;
            }
            PathEl::LineTo(point) => current.push(point),
            PathEl::QuadTo(control, end) => {
                let from = current.last().copied().unwrap_or(start);
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    let mt = 1.0 - t;
                    current.push(
                        (from.to_vec2() * (mt * mt)
                            + control.to_vec2() * (2.0 * mt * t)
                            + end.to_vec2() * (t * t))
                            .to_point(),
                    );
                }
            }
            PathEl::CurveTo(first, second, end) => {
                let from = current.last().copied().unwrap_or(start);
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    let mt = 1.0 - t;
                    current.push(
                        (from.to_vec2() * (mt * mt * mt)
                            + first.to_vec2() * (3.0 * mt * mt * t)
                            + second.to_vec2() * (3.0 * mt * t * t)
                            + end.to_vec2() * (t * t * t))
                            .to_point(),
                    );
                }
            }
            PathEl::ClosePath => {
                if !current.is_empty() {
                    lines.push((std::mem::take(&mut current), true));
                }
            }
        }
    }
    if !current.is_empty() {
        lines.push((current, false));
    }
    lines
}

/// The nonzero winding number of `path` around `point`. Every subpath counts as closed, as
/// when it is filled.
fn winding(path: &Flat, point: Point) -> i32 {
    let mut winding = 0;
    for (line, _) in &path.0 {
        let closing = line.last().copied().zip(line.first().copied());
        for (from, to) in line
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
        {
            let side = (to - from).cross(point - from);
            if from.y <= point.y {
                if to.y > point.y && side > 0.0 {
                    winding += 1;
                }
            } else if to.y <= point.y && side < 0.0 {
                winding -= 1;
            }
        }
    }
    winding
}

/// The winding number around `point` of an outline that is only queried a few times.
fn covers(path: &BezPath, point: Point) -> bool {
    winding(&flat(path, OUTLINE_STEPS), point) != 0
}

fn segment_distance(point: Point, from: Point, to: Point) -> f64 {
    let along = to - from;
    let length = along.hypot2();
    let t = if length > 0.0 {
        ((point - from).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    point.distance(from + along * t)
}

/// The distance from `point` to the centre line, including closing segments.
fn centre_distance(path: &Flat, point: Point) -> f64 {
    let mut distance = f64::INFINITY;
    for (line, closed) in &path.0 {
        let closing = (*closed && line.len() > 1).then(|| (line[line.len() - 1], line[0]));
        for (from, to) in line
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
        {
            distance = distance.min(segment_distance(point, from, to));
        }
        if let [only] = line[..] {
            distance = distance.min(point.distance(only));
        }
    }
    distance
}

/// Grid points over `bounds`, enough to sample every join and cap.
fn samples(bounds: Rect) -> impl Iterator<Item = Point> {
    const COUNT: usize = 90;
    (0..COUNT).flat_map(move |row| {
        (0..COUNT).map(move |column| {
            Point::new(
                bounds.x0 + bounds.width() * (column as f64 + 0.37) / COUNT as f64,
                bounds.y0 + bounds.height() * (row as f64 + 0.61) / COUNT as f64,
            )
        })
    })
}

fn paths() -> Vec<(&'static str, BezPath)> {
    let mut zigzag = BezPath::new();
    zigzag.move_to((0.0, 0.0));
    zigzag.line_to((40.0, 0.0));
    zigzag.line_to((10.0, 8.0));
    zigzag.line_to((50.0, 30.0));
    zigzag.line_to((50.0, 60.0));
    // A reversal: the segment folds back onto itself.
    zigzag.line_to((50.0, 45.0));
    zigzag.line_to((20.0, 70.0));

    let mut curves = BezPath::new();
    curves.move_to((0.0, 0.0));
    curves.quad_to((30.0, 60.0), (60.0, 0.0));
    curves.curve_to((80.0, -40.0), (100.0, 80.0), (120.0, 10.0));

    let mut loop_curve = BezPath::new();
    loop_curve.move_to((0.0, 0.0));
    loop_curve.curve_to((120.0, 80.0), (-40.0, 80.0), (80.0, 0.0));

    let mut square = BezPath::new();
    square.move_to((0.0, 0.0));
    square.line_to((50.0, 0.0));
    square.line_to((50.0, 50.0));
    square.line_to((0.0, 50.0));
    square.close_path();

    let mut figure = BezPath::new();
    figure.move_to((0.0, 0.0));
    figure.curve_to((60.0, 60.0), (60.0, -60.0), (0.0, 0.0));
    figure.curve_to((-60.0, 60.0), (-60.0, -60.0), (0.0, 0.0));
    figure.close_path();
    figure.move_to((90.0, 0.0));
    figure.line_to((120.0, 30.0));
    figure.line_to((90.0, 30.0));
    figure.close_path();

    vec![
        ("zigzag", zigzag),
        ("curves", curves),
        ("loop", loop_curve),
        ("square", square),
        ("figure", figure),
    ]
}

#[test]
fn round_strokes_cover_exactly_the_points_within_half_the_width() {
    for (name, path) in paths() {
        for width in [0.5, 6.0, 25.0] {
            let half = width / 2.0;
            let outline = flat(&stroke(&path, &Stroke::new(width), 0.01), OUTLINE_STEPS);
            let centre = flat(&path, CENTRE_STEPS);
            let bounds = path.control_box().inflate(half + 2.0, half + 2.0);
            for point in samples(bounds) {
                let distance = centre_distance(&centre, point);
                if (distance - half).abs() < 0.05 {
                    continue;
                }
                assert_eq!(
                    winding(&outline, point) != 0,
                    distance < half,
                    "{name}, width {width}, at {point:?} ({distance} from the centre line)",
                );
            }
        }
    }
}

/// The distance from `point` to the boundary of a filled outline.
fn boundary_distance(path: &Flat, point: Point) -> f64 {
    let mut distance = f64::INFINITY;
    for (line, _) in &path.0 {
        let closing = line.last().copied().zip(line.first().copied());
        for (from, to) in line
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
        {
            distance = distance.min(segment_distance(point, from, to));
        }
    }
    distance
}

fn reference(path: &BezPath, width: f64, join: Join, cap: Cap, limit: f64) -> BezPath {
    let join = match join {
        Join::Bevel => kurbo::Join::Bevel,
        Join::Miter => kurbo::Join::Miter,
        Join::Round => kurbo::Join::Round,
    };
    let cap = match cap {
        Cap::Butt => kurbo::Cap::Butt,
        Cap::Round => kurbo::Cap::Round,
        Cap::Square => kurbo::Cap::Square,
    };
    let style = kurbo::Stroke::new(width)
        .with_join(join)
        .with_caps(cap)
        .with_miter_limit(limit);
    let elements = path.iter().map(|element| {
        let point = |point: Point| kurbo::Point::new(point.x, point.y);
        match element {
            PathEl::MoveTo(p) => kurbo::PathEl::MoveTo(point(p)),
            PathEl::LineTo(p) => kurbo::PathEl::LineTo(point(p)),
            PathEl::QuadTo(a, b) => kurbo::PathEl::QuadTo(point(a), point(b)),
            PathEl::CurveTo(a, b, c) => kurbo::PathEl::CurveTo(point(a), point(b), point(c)),
            PathEl::ClosePath => kurbo::PathEl::ClosePath,
        }
    });
    let outline = kurbo::stroke(elements, &style, &kurbo::StrokeOpts::default(), 1.0e-3);
    outline
        .iter()
        .map(|element| {
            let point = |point: kurbo::Point| Point::new(point.x, point.y);
            match element {
                kurbo::PathEl::MoveTo(p) => PathEl::MoveTo(point(p)),
                kurbo::PathEl::LineTo(p) => PathEl::LineTo(point(p)),
                kurbo::PathEl::QuadTo(a, b) => PathEl::QuadTo(point(a), point(b)),
                kurbo::PathEl::CurveTo(a, b, c) => PathEl::CurveTo(point(a), point(b), point(c)),
                kurbo::PathEl::ClosePath => PathEl::ClosePath,
            }
        })
        .collect()
}

#[test]
fn miter_and_bevel_joins_and_square_and_butt_caps_match_kurbo() {
    for (name, path) in paths() {
        for (join, cap, limit) in [
            (Join::Miter, Cap::Butt, 4.0),
            (Join::Miter, Cap::Square, 10.0),
            (Join::Miter, Cap::Butt, 1.0),
            (Join::Bevel, Cap::Square, 4.0),
            (Join::Round, Cap::Butt, 4.0),
        ] {
            let width = 8.0;
            let style = Stroke::new(width)
                .with_join(join)
                .with_cap(cap)
                .with_miter_limit(limit);
            let outline = flat(&stroke(&path, &style, 0.01), OUTLINE_STEPS);
            let expected = flat(&reference(&path, width, join, cap, limit), OUTLINE_STEPS);
            let bounds = path.control_box().inflate(width * limit, width * limit);
            let mut compared = 0;
            for point in samples(bounds) {
                if boundary_distance(&expected, point) < 0.1 {
                    continue;
                }
                let inside = winding(&expected, point) != 0;
                compared += 1;
                assert_eq!(
                    winding(&outline, point) != 0,
                    inside,
                    "{name}, {join:?} joins, {cap:?} caps, limit {limit}, at {point:?}",
                );
            }
            assert!(compared > 7_000, "{name}: {compared} points compared");
        }
    }
}

fn line(from: (f64, f64), to: (f64, f64)) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(from);
    path.line_to(to);
    path
}

fn subpaths(path: &BezPath) -> usize {
    path.iter()
        .filter(|element| matches!(element, PathEl::MoveTo(_)))
        .count()
}

#[test]
fn dashes_follow_the_pattern_and_phase_of_each_subpath() {
    let butt = Stroke::new(2.0).with_cap(Cap::Butt);
    let mut path = line((0.0, 0.0), (10.0, 0.0));
    path.move_to((0.0, 10.0));
    path.line_to((10.0, 10.0));
    // Each subpath restarts at the phase: off 0–1, on 1–4, off 4–5, on 5–8, off 8–9, on 9–10.
    let outline = stroke(&path, &butt.clone().with_dashes(3.0, [3.0, 1.0]), 0.01);
    assert_eq!(subpaths(&outline), 6);
    for y in [0.0, 10.0] {
        for (x, on) in [
            (0.5, false),
            (2.0, true),
            (4.5, false),
            (6.0, true),
            (8.5, false),
            (9.5, true),
        ] {
            assert_eq!(covers(&outline, Point::new(x, y)), on, "at ({x}, {y})");
        }
    }

    // A pattern with an odd number of lengths repeats: on 2, off 2.
    let odd = stroke(
        line((0.0, 0.0), (10.0, 0.0)),
        &butt.with_dashes(-4.0, [2.0]),
        0.01,
    );
    assert_eq!(subpaths(&odd), 3);
    assert_eq!(odd.bounding_box(), Rect::new(0.0, -1.0, 10.0, 1.0));
}

#[test]
fn a_dash_across_the_start_of_a_closed_subpath_stays_one_dash() {
    let mut square = BezPath::new();
    square.move_to((0.0, 0.0));
    square.line_to((10.0, 0.0));
    square.line_to((10.0, 10.0));
    square.line_to((0.0, 10.0));
    square.close_path();
    // On 0–6, off 6–9, on 9–15, …, on 27–33, off 33–36, on 36–42: the last dash runs across
    // the start and continues into the first, leaving four dashes instead of five.
    let style = Stroke::new(1.0)
        .with_cap(Cap::Butt)
        .with_join(Join::Miter)
        .with_dashes(0.0, [6.0, 3.0]);
    let outline = stroke(&square, &style, 0.01);
    assert_eq!(subpaths(&outline), 4);
    assert!(covers(&outline, Point::new(0.0, 0.0)));
    // The corner of the merged dash has a miter, not two butt ends.
    assert!(covers(&outline, Point::new(-0.4, -0.4)));

    // A pattern longer than the subpath strokes it as if solid.
    let whole = stroke(&square, &style.with_dashes(0.0, [100.0, 1.0]), 0.01);
    assert_eq!(subpaths(&whole), 2);
}

#[test]
fn zero_length_dashes_are_dots_with_round_and_square_caps() {
    let path = line((0.0, 0.0), (20.0, 0.0));
    let round = Stroke::new(2.0).with_dashes(0.0, [0.0, 5.0]);
    // As in Skia, a dash that starts exactly at the end of the path is not drawn.
    let dots = stroke(&path, &round, 0.01);
    assert_eq!(subpaths(&dots), 4);
    for x in [0.0, 5.0, 10.0, 15.0] {
        assert!(covers(&dots, Point::new(x, 0.9)), "dot at {x}");
    }
    assert!(!covers(&dots, Point::new(2.5, 0.0)));

    let square = stroke(&path, &round.clone().with_cap(Cap::Square), 0.01);
    assert_eq!(subpaths(&square), 4);
    assert!(covers(&square, Point::new(5.9, 0.9)));

    let butt = stroke(&path, &round.with_cap(Cap::Butt), 0.01);
    assert!(butt.is_empty());
}

#[test]
fn degenerate_subpaths_draw_dots_only_with_round_caps() {
    let mut path = BezPath::new();
    path.move_to((5.0, 5.0));
    path.close_path();
    path.move_to((20.0, 5.0));
    path.line_to((20.0, 5.0));
    // A lone move draws nothing.
    path.move_to((40.0, 5.0));
    let round = stroke(&path, &Stroke::new(4.0), 0.01);
    assert_eq!(subpaths(&round), 2);
    assert!(covers(&round, Point::new(5.0, 6.9)));
    assert!(covers(&round, Point::new(21.9, 5.0)));
    assert!(!covers(&round, Point::new(40.0, 5.0)));
    let bounds = round.bounding_box();
    assert!((bounds.x0 - 3.0).abs() < 1e-9 && (bounds.x1 - 22.0).abs() < 1e-9);

    for cap in [Cap::Butt, Cap::Square] {
        assert!(stroke(&path, &Stroke::new(4.0).with_cap(cap), 0.01).is_empty());
    }
}

#[test]
fn invalid_styles_and_paths_stroke_nothing_or_solid_lines() {
    let path = line((0.0, 0.0), (10.0, 0.0));
    assert!(stroke(&path, &Stroke::new(0.0), 0.01).is_empty());
    assert!(stroke(&path, &Stroke::new(f64::NAN), 0.01).is_empty());
    assert!(stroke(&path, &Stroke::new(1.0), f64::NAN).is_empty());
    let mut no_move = BezPath::new();
    no_move.line_to((1.0, 1.0));
    assert!(stroke(&no_move, &Stroke::new(1.0), 0.01).is_empty());

    // Patterns PDF does not allow stroke solid lines.
    let solid = stroke(&path, &Stroke::new(2.0).with_cap(Cap::Butt), 0.01);
    for pattern in [vec![0.0, 0.0], vec![-1.0, 2.0], vec![f64::INFINITY, 1.0]] {
        let style = Stroke::new(2.0)
            .with_cap(Cap::Butt)
            .with_dashes(0.0, pattern);
        assert_eq!(stroke(&path, &style, 0.01), solid);
    }
    // So does a pattern too fine to dash.
    let fine = Stroke::new(2.0)
        .with_cap(Cap::Butt)
        .with_dashes(0.0, [1.0e-6, 1.0e-6]);
    assert_eq!(stroke(&path, &fine, 0.01), solid);
}

#[test]
fn flattening_follows_the_tolerance_on_the_offset_edges() {
    let mut arc = BezPath::new();
    arc.move_to((0.0, 0.0));
    arc.curve_to((0.0, 55.228), (44.772, 100.0), (100.0, 100.0));
    for tolerance in [0.5, 0.01] {
        let outline = stroke(&arc, &Stroke::new(40.0).with_cap(Cap::Butt), tolerance);
        let centre = flat(&arc, CENTRE_STEPS);
        let mut worst: f64 = 0.0;
        for (line, _) in polylines(&outline, 1) {
            for point in line {
                let distance = centre_distance(&centre, point);
                // Points on the edges are half a width from the centre line; inner joins pass
                // through the centre line itself.
                if distance > 1.0 {
                    worst = worst.max((distance - 20.0).abs());
                }
            }
        }
        assert!(worst <= tolerance * 1.5, "tolerance {tolerance}: {worst}");
    }
}
