use crate::interpreter::syntax::content::ops::{LineCap, LineJoin, Transform};

pub(crate) fn convert_transform(t: Transform) -> crate::geometry::Affine {
    crate::geometry::Affine::new([
        t.0.as_f64(),
        t.1.as_f64(),
        t.2.as_f64(),
        t.3.as_f64(),
        t.4.as_f64(),
        t.5.as_f64(),
    ])
}

pub(crate) fn convert_line_cap(lc: LineCap) -> crate::geometry::Cap {
    match lc.0.as_i64() {
        0 => crate::geometry::Cap::Butt,
        1 => crate::geometry::Cap::Round,
        2 => crate::geometry::Cap::Square,
        _ => crate::geometry::Cap::Butt,
    }
}

pub(crate) fn convert_line_join(lc: LineJoin) -> crate::geometry::Join {
    match lc.0.as_i64() {
        0 => crate::geometry::Join::Miter,
        1 => crate::geometry::Join::Round,
        2 => crate::geometry::Join::Bevel,
        _ => crate::geometry::Join::Miter,
    }
}
