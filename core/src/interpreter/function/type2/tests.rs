use crate::interpreter::function::Function;

use crate::interpreter::syntax::object::Object;
use crate::interpreter::syntax::object::{Dict, FromBytes};

#[test]
fn simple() {
    let func = Function::new(&Object::Dict(
        Dict::from_bytes(
            b"<<
              /FunctionType 2
              /Domain [ 0  1 ]
              /C0 [ 0 20  ]
              /C1 [ 30 -50 ]
              /N 1
            >>",
        )
        .unwrap(),
    ))
    .unwrap();

    assert_eq!(func.eval_one(&[0.0]).unwrap(), [0.0, 20.0]);
    assert_eq!(func.eval_one(&[0.5]).unwrap(), [15.0, -15.0]);
    assert_eq!(func.eval_one(&[1.0]).unwrap(), [30.0, -50.0]);
}

#[test]
fn with_exponent() {
    let func = Function::new(&Object::Dict(
        Dict::from_bytes(
            b"<<
              /FunctionType 2
              /Domain [ 0  1 ]
              /C0 [ 0  ]
              /C1 [ 30 ]
              /N 2
            >>",
        )
        .unwrap(),
    ))
    .unwrap();

    assert_eq!(func.eval_one(&[0.5]), Some(vec![7.5]));
}

#[test]
fn clamp_domain() {
    let func = Function::new(&Object::Dict(
        Dict::from_bytes(
            b"<<
              /FunctionType 2
              /Domain [ 0.2  0.8 ]
              /C0 [ 0  ]
              /C1 [ 30 ]
              /N 2
            >>",
        )
        .unwrap(),
    ))
    .unwrap();

    assert_eq!(
        func.eval_one(&[0.0]).as_ref(),
        func.eval_one(&[0.2]).as_ref(),
    );
    assert_eq!(
        func.eval_one(&[-10.]).as_ref(),
        func.eval_one(&[0.2]).as_ref(),
    );
    assert_eq!(
        func.eval_one(&[0.8]).as_ref(),
        func.eval_one(&[0.8]).as_ref(),
    );
    assert_eq!(
        func.eval_one(&[1.2]).as_ref(),
        func.eval_one(&[1.0]).as_ref(),
    );
}

#[test]
fn clamp_range() {
    let func = Function::new(&Object::Dict(
        Dict::from_bytes(
            b"<<
              /FunctionType 2
              /Domain [ 0.0  1.0 ]
              /Range [10.0 20.0]
              /C0 [ 0  ]
              /C1 [ 30 ]
              /N 1
            >>",
        )
        .unwrap(),
    ))
    .unwrap();

    assert_eq!(func.eval_one(&[0.0]), Some(vec![10.0]));
    assert_eq!(func.eval_one(&[0.5]), Some(vec![15.0]));
    assert_eq!(func.eval_one(&[1.0]), Some(vec![20.0]));
}
