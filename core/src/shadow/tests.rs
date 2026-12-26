use super::{BlurredBox, REACH, corner_inset, normal, normal_deviations};
use crate::geometry::{ParamCurve, PathSeg, Point, Shape};

const SQUARE: [(f32, f32); 4] = [(0.0, 0.0); 4];

fn blurred(width: f32, height: f32, radii: [(f32, f32); 4], deviation: f32) -> BlurredBox {
    BlurredBox {
        width,
        height,
        radii,
        deviation,
    }
}

#[track_caller]
fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

/// The blur as the sum over small squares of the box.
fn summed(shape: &BlurredBox, x: f32, y: f32) -> f32 {
    const STEP: f64 = 0.05;
    let deviation = f64::from(shape.deviation);
    let density = |distance: f64| {
        (-distance * distance / (2.0 * deviation * deviation)).exp()
            / (deviation * std::f64::consts::TAU.sqrt())
    };
    let count = |length: f32| (f64::from(length) / STEP).round() as u32;
    let mut sum = 0.0;
    for row in 0..count(shape.height) {
        let slice_y = (f64::from(row) + 0.5) * STEP;
        let (left, right) = shape.edges(slice_y as f32);
        for column in 0..count(shape.width) {
            let slice_x = (f64::from(column) + 0.5) * STEP;
            if (left..right).contains(&(slice_x as f32)) {
                sum += density(slice_x - f64::from(x)) * density(slice_y - f64::from(y));
            }
        }
    }
    (sum * STEP * STEP) as f32
}

#[test]
fn the_normal_distribution() {
    for (deviations, expected) in [
        (0.0, 0.5),
        (0.5, 0.691_46),
        (1.0, 0.841_34),
        (2.0, 0.977_25),
    ] {
        // It ends at three deviations, which moves it by a thousandth.
        assert_near(normal(deviations), expected, 2e-3);
        assert_near(normal(-deviations), 1.0 - expected, 2e-3);
    }
    assert_eq!(normal(REACH), 1.0);
    assert_eq!(normal(-REACH), 0.0);
    assert_eq!(normal(f32::INFINITY), 1.0);
    assert_eq!(normal(f32::NEG_INFINITY), 0.0);
}

#[test]
fn insets_of_a_corner() {
    assert_eq!(corner_inset((4.0, 2.0), 0.0), 4.0);
    assert_eq!(corner_inset((4.0, 2.0), 2.0), 0.0);
    assert_near(corner_inset((4.0, 2.0), 1.0), 0.535_9, 1e-4);
    assert_eq!(corner_inset((0.0, 0.0), 0.0), 0.0);
}

#[test]
fn a_blurred_box_is_the_convolution_of_the_box() {
    let shapes = [
        blurred(12.0, 8.0, SQUARE, 1.5),
        blurred(12.0, 8.0, [(3.0, 3.0); 4], 1.0),
        // Corners that overlap in height, and a box smaller than its blur.
        blurred(
            10.0,
            8.0,
            [(6.0, 7.0), (0.0, 0.0), (4.0, 5.0), (2.0, 1.0)],
            0.8,
        ),
        blurred(2.0, 2.0, [(1.0, 1.0); 4], 1.5),
    ];
    for shape in shapes {
        for y in [-1.0, 0.0, 0.7, 2.5, 4.0, 7.5, 9.0] {
            let row = shape.row(y);
            for x in [-1.5, 0.0, 0.6, 3.0, 6.0, 9.7, 12.5] {
                assert_near(row.at(x), summed(&shape, x, y), 6e-3);
            }
        }
    }
}

#[test]
fn nothing_is_left_behind_the_reach_of_the_blur() {
    let shape = blurred(40.0, 30.0, [(5.0, 5.0); 4], 2.0);
    assert_eq!(shape.reach(), 6.0);
    assert_eq!(shape.row(-6.0).at(20.0), 0.0);
    assert_eq!(shape.row(15.0).at(-6.0), 0.0);
    assert_eq!(shape.row(15.0).at(46.0), 0.0);
    assert_eq!(shape.row(15.0).at(20.0), 1.0);
    // The plateau goes on without a step.
    let row = shape.row(1.0);
    assert_near(row.at(10.999), row.at(11.0), 1e-4);
}

#[test]
fn deviations_are_the_inverse_of_the_distribution() {
    for share in [0.01, 0.2, 0.5, 0.7, 0.99] {
        assert_near(normal(normal_deviations(share)), share, 1e-5);
    }
    assert_eq!(normal_deviations(0.5), 0.0);
    assert_eq!(normal_deviations(1.0), REACH);
    assert_eq!(normal_deviations(0.0), -REACH);
}

#[test]
fn an_outline_moves_the_edge() {
    let shape = blurred(40.0, 20.0, [(10.0, 10.0); 4], 1.0);
    for distance in [-2.0, 0.0, 3.0] {
        let bounds = shape.outline(distance).bounding_box();
        let edges = [bounds.x0, bounds.y0, bounds.x1, bounds.y1];
        let expected = [-distance, -distance, 40.0 + distance, 20.0 + distance];
        assert!(
            edges
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-9),
            "{edges:?}"
        );
        // Every corner is a quarter circle around the same center.
        let path = shape.outline(distance);
        let corner = path.segments().find_map(|segment| match segment {
            PathSeg::Cubic(curve) => Some(curve.eval(0.5) - Point::new(10.0, 10.0)),
            _ => None,
        });
        let radius = corner.map_or(0.0, |middle| middle.hypot());
        assert!((radius - 10.0 - distance).abs() < 0.01, "{radius}");
    }
}
