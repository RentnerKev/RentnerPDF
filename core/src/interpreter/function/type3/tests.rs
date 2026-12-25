use super::*;
use crate::interpreter::syntax::object::FromBytes;

#[test]
fn simple() {
    let data = b"<<
  /FunctionType 3
  /Domain [-7 7]
  /Functions [
    << /FunctionType 2
       /Domain [0 1]
       /C0 [0.5 0.5 0.5]
       /C1 [0.5 0.5 0.5]
       /N 1
    >>
    << /FunctionType 2
       /Domain [0 1]
       /C0 [0.7 0.7 0.7]
       /C1 [0.7 0.7 0.7]
       /N 1
    >>
  ]
  /Bounds [0]
  /Encode [0 1 0 1]
>>";

    let dict = Object::from_bytes(data).unwrap();
    let function = Function::new(&dict).unwrap();

    assert_eq!(
        function.eval_one(&[-7.0]).unwrap().as_slice(),
        &[0.5, 0.5, 0.5]
    );
    assert_eq!(
        function.eval_one(&[-3.0]).unwrap().as_slice(),
        &[0.5, 0.5, 0.5]
    );
    assert_eq!(
        function.eval_one(&[-0.5]).unwrap().as_slice(),
        &[0.5, 0.5, 0.5]
    );
    assert_eq!(
        function.eval_one(&[0.0]).unwrap().as_slice(),
        &[0.7, 0.7, 0.7]
    );
    assert_eq!(
        function.eval_one(&[7.0]).unwrap().as_slice(),
        &[0.7, 0.7, 0.7]
    );
}
