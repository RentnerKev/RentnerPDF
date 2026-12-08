use crate::hayro_syntax::content::ops::{LineCap, LineJoin, Transform};

pub(crate) fn convert_transform(t: Transform) -> crate::kurbo::Affine {
    crate::kurbo::Affine::new([
        t.0.as_f64(),
        t.1.as_f64(),
        t.2.as_f64(),
        t.3.as_f64(),
        t.4.as_f64(),
        t.5.as_f64(),
    ])
}

pub(crate) fn convert_line_cap(lc: LineCap) -> crate::kurbo::Cap {
    match lc.0.as_i64() {
        0 => crate::kurbo::Cap::Butt,
        1 => crate::kurbo::Cap::Round,
        2 => crate::kurbo::Cap::Square,
        _ => crate::kurbo::Cap::Butt,
    }
}

pub(crate) fn convert_line_join(lc: LineJoin) -> crate::kurbo::Join {
    match lc.0.as_i64() {
        0 => crate::kurbo::Join::Miter,
        1 => crate::kurbo::Join::Round,
        2 => crate::kurbo::Join::Bevel,
        _ => crate::kurbo::Join::Miter,
    }
}
