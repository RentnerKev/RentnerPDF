use crate::interpreter::syntax::content::TypedIter;
use crate::interpreter::syntax::content::ops::{
    BeginMarkedContentWithProperties, ClosePath, EndMarkedContent, FillPathNonZero, InlineImage,
    LineTo, MarkedContentPointWithProperties, MoveTo, NonStrokeColorDeviceRgb, NonStrokeColorNamed,
    SetGraphicsState, StrokeColorNamed, Transform, TypedInstruction,
};
use crate::interpreter::syntax::object::Name;
use crate::interpreter::syntax::object::Number;
use crate::interpreter::syntax::object::Object;
use crate::interpreter::syntax::object::{Dict, FromBytes};
fn n(num: i32) -> Number {
    Number::from_i32(num)
}

#[test]
fn basic_ops_1() {
    let input = b"
1 0 0 -1 0 200 cm
/g0 gs
1 0 0 rg
";

    let mut iter = TypedIter::new(input);

    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::Transform(Transform(a, b, c, d, e, f)))
            if [a, b, c, d, e, f] == [n(1), n(0), n(0), n(-1), n(0), n(200)]
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::SetGraphicsState(SetGraphicsState(name)))
            if name.as_ref() == b"g0"
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::NonStrokeColorDeviceRgb(NonStrokeColorDeviceRgb(r, g, b)))
            if [r, g, b] == [n(1), n(0), n(0)]
    ));
    assert!(iter.next().is_none());
}

#[test]
fn basic_ops_2() {
    let input = b"
20 20 m
180 20 l
180 180 l
20 180 l
h
f
";

    let mut iter = TypedIter::new(input);

    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::MoveTo(MoveTo(x, y))) if [x, y] == [n(20), n(20)]
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(180), n(20)]
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(180), n(180)]
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::LineTo(LineTo(x, y))) if [x, y] == [n(20), n(180)]
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::ClosePath(ClosePath))
    ));
    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::FillPathNonZero(FillPathNonZero))
    ));
    assert!(iter.next().is_none());
}

#[test]
fn display_ops() {
    let mut iter = TypedIter::new(
        b"h 2 w 1 0 0 RG 0 0 10 20 re 10 20 m 30 20 60 40 90 80 c \
              0.1 0.2 SC 0.0 scn 1.0 /Spot SCN (Hello) Tj <00FF> Tj foo",
    );

    assert_eq!(format!("{}", iter.next().unwrap()), "ClosePath");
    assert_eq!(format!("{}", iter.next().unwrap()), "LineWidth(2)");
    assert_eq!(
        format!("{}", iter.next().unwrap()),
        "StrokeColorDeviceRgb(1 0 0)"
    );
    assert_eq!(format!("{}", iter.next().unwrap()), "RectPath(0 0 10 20)");
    assert_eq!(format!("{}", iter.next().unwrap()), "MoveTo(10 20)");
    assert_eq!(
        format!("{}", iter.next().unwrap()),
        "CubicTo(30 20 60 40 90 80)"
    );
    assert_eq!(format!("{}", iter.next().unwrap()), "StrokeColor(0.1 0.2)");
    assert_eq!(
        format!("{}", iter.next().unwrap()),
        "NonStrokeColorNamed(0.0)"
    );
    assert_eq!(
        format!("{}", iter.next().unwrap()),
        "StrokeColorNamed(1.0 /Spot)"
    );
    assert_eq!(format!("{}", iter.next().unwrap()), "ShowText(\"Hello\")");
    assert_eq!(format!("{}", iter.next().unwrap()), "ShowText([0, 255])");
    assert_eq!(format!("{}", iter.next().unwrap()), "Fallback(foo)");
    assert!(iter.next().is_none());
}

#[test]
fn scn() {
    let input = b"
0.0 scn
1.0 1.0 1.0 /DeviceRgb SCN
";

    let mut iter = TypedIter::new(input);

    match iter.next() {
        Some(TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(nums, None))) => {
            assert_eq!(nums.as_slice(), &[Number::from_f32(0.0)]);
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    match iter.next() {
        Some(TypedInstruction::StrokeColorNamed(StrokeColorNamed(nums, Some(name)))) => {
            assert_eq!(
                nums.as_slice(),
                &[
                    Number::from_f32(1.0),
                    Number::from_f32(1.0),
                    Number::from_f32(1.0)
                ]
            );
            assert_eq!(name.as_ref(), b"DeviceRgb");
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    assert!(iter.next().is_none());
}

#[test]
fn scn_device_n_pattern() {
    let input = [b"0.5 ".repeat(32), b"/P0 scn 0 0 m".to_vec()].concat();

    let mut iter = TypedIter::new(&input);

    match iter.next() {
        Some(TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(nums, Some(name)))) => {
            assert_eq!(nums.as_slice(), &[Number::from_f32(0.5); 32]);
            assert_eq!(name.as_ref(), b"P0");
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    assert!(matches!(iter.next(), Some(TypedInstruction::MoveTo(_))));
    assert!(iter.next().is_none());
}

#[test]
fn dp() {
    let input = b"/Attribute<</ShowCenterPoint false >> DP";

    let mut iter = TypedIter::new(input);

    match iter.next() {
        Some(TypedInstruction::MarkedContentPointWithProperties(
            MarkedContentPointWithProperties(name, object),
        )) => {
            assert_eq!(name.as_ref(), b"Attribute");
            assert_eq!(
                object,
                &Object::Dict(Dict::from_bytes(b"<</ShowCenterPoint false >>").unwrap())
            );
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    assert!(iter.next().is_none());
}

#[test]
fn bdc_with_dict() {
    let input = b"/Span << /MCID 0 /Alt (Alt)>> BDC EMC";

    let mut iter = TypedIter::new(input);

    match iter.next() {
        Some(TypedInstruction::BeginMarkedContentWithProperties(
            BeginMarkedContentWithProperties(name, object),
        )) => {
            assert_eq!(name.as_ref(), b"Span");
            assert_eq!(
                object,
                &Object::Dict(Dict::from_bytes(b"<< /MCID 0 /Alt (Alt)>>").unwrap())
            );
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::EndMarkedContent(EndMarkedContent))
    ));
    assert!(iter.next().is_none());
}

#[test]
fn bdc_with_name() {
    let input = b"/Span /Name BDC EMC";

    let mut iter = TypedIter::new(input);

    match iter.next() {
        Some(TypedInstruction::BeginMarkedContentWithProperties(
            BeginMarkedContentWithProperties(name, object),
        )) => {
            assert_eq!(name.as_ref(), b"Span");
            assert_eq!(object, &Object::Name(Name::new_unescaped(b"Name")));
        }
        other => panic!("unexpected instruction: {other:?}"),
    }

    assert!(matches!(
        iter.next(),
        Some(TypedInstruction::EndMarkedContent(EndMarkedContent))
    ));
    assert!(iter.next().is_none());
}

#[test]
fn inline_image_data_ending_in_ei() {
    // The image data `xEI` ends in the bytes of `EI`, and the real `EI` follows at once.
    // Data `xEIx` has an `EI` followed by a regular character, so it is no end either.
    for (input, data) in [
        (&b"BI /W 3 /H 1 /BPC 8 /CS /G ID xEIEI Q"[..], &b"xEI"[..]),
        (b"BI /W 4 /H 1 /BPC 8 /CS /G ID xEIx EI Q", b"xEIx "),
    ] {
        let mut iter = TypedIter::new(input);

        match iter.next() {
            Some(TypedInstruction::InlineImage(InlineImage(stream))) => {
                assert_eq!(stream.raw_data().as_ref(), data);
            }
            other => panic!("unexpected instruction: {other:?}"),
        }

        assert!(matches!(
            iter.next(),
            Some(TypedInstruction::RestoreState(_))
        ));
        assert!(iter.next().is_none());
    }
}
