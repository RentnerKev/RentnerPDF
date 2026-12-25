use super::{BezPath, Error, encode};

#[test]
fn rounded_contours_keep_the_font_writer_encoding() -> Result<(), Error> {
    let mut path = BezPath::new();
    path.move_to((-0.5, -3.5));
    path.quad_to((0.5, 5.5), (1.5, 5.5));
    path.quad_to((2.5, 5.5), (12.5, -3.5));
    path.line_to((-0.5, -3.5));
    path.close_path();
    path.move_to((300.0, 100.0));
    path.line_to((301.0, 100.0));
    path.line_to((302.0, 100.0));
    path.line_to((303.0, 100.0));

    let glyph = encode(&path, 4)?;
    assert_eq!(
        (glyph.point_count, glyph.contour_count, glyph.x_min),
        (8, 2, 0)
    );
    // Complete simple glyph produced by write-fonts 0.48.1.
    assert_eq!(
        glyph.bytes,
        [
            0, 2, 0, 0, 255, 253, 1, 47, 0, 100, // contours and control bounds
            0, 3, 0, 7, 0, 0, // contour ends and no instructions
            21, 54, 50, 23, 37, 59, 2, // flags with the last three repeated
            1, 2, 10, 1, 31, 1, 1, 1, // x deltas
            3, 9, 9, 103, 0, // y deltas and even alignment
        ]
    );
    Ok(())
}

#[test]
fn splits_flag_runs_and_keeps_two_trailing_flags_literal() -> Result<(), Error> {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    for _ in 1..258 {
        path.line_to((0.0, 0.0));
    }
    let glyph = encode(&path, 4)?;
    assert_eq!(glyph.point_count, 258);
    assert_eq!(&glyph.bytes[14..], &[0x39, 255, 0x31, 0x31]);
    Ok(())
}
