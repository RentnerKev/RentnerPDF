use crate::interpreter::function::type4::{PostScriptOp, Type4, parse_procedure};
use crate::interpreter::function::{Function, FunctionType, Interval, Repr};
use std::f32::consts::LN_10;
use std::sync::Arc;

use crate::interpreter::syntax::object::Number;

#[test]
fn lex_1() {
    let program = b"{ copy dup 2.0 exch roll }";
    let parsed = parse_procedure(program).unwrap();

    assert_eq!(
        parsed,
        vec![
            PostScriptOp::Copy,
            PostScriptOp::Dup,
            PostScriptOp::Number(Number::from_f32(2.0)),
            PostScriptOp::Exch,
            PostScriptOp::Roll,
        ]
    );
}

#[test]
fn lex_3() {
    let program = b" {  {dup exch} if {0} {1} ifelse }";
    let parsed = parse_procedure(program).unwrap();

    assert_eq!(
        parsed,
        vec![
            PostScriptOp::If(vec![PostScriptOp::Dup, PostScriptOp::Exch]),
            PostScriptOp::IfElse(
                vec![PostScriptOp::Number(Number::from_i32(0))],
                vec![PostScriptOp::Number(Number::from_i32(1))]
            )
        ]
    );
}

fn op_impl(prog: &str, out: &[f32]) {
    let procedure = format!("{{{prog}}}");
    let procedure = parse_procedure(procedure.as_bytes()).unwrap();

    let type4 = Type4 { program: procedure };
    let stack = type4.run(&[]).unwrap();
    let res = stack.items().iter().map(|i| i.as_f32()).collect::<Vec<_>>();

    assert_eq!(res.as_slice(), out);
}

#[test]
fn op_abs() {
    op_impl("4.5 abs", &[4.5]);
    op_impl("-3 abs", &[3.0]);
    op_impl("0 abs", &[0.0]);
}

#[test]
fn op_atan() {
    op_impl("0 1 atan", &[0.0]);
    op_impl("1 0 atan", &[90.0]);
    op_impl("-100 0 atan", &[270.0]);
    op_impl("4 4 atan", &[45.0]);
}

#[test]
fn op_ceiling() {
    op_impl("3.2 ceiling", &[4.0]);
    op_impl("-4.8 ceiling", &[-4.0]);
    op_impl("99 ceiling", &[99.0]);
}

#[test]
fn op_cos() {
    op_impl("0 cos", &[1.0]);
    // Should be zero, but floating point impreciseness.
    op_impl("90 cos", &[-4.371139e-8]);
}

#[test]
fn op_cvi() {
    op_impl("-47.8 cvi", &[-47.0]);
    op_impl("520.9 cvi", &[520.0]);
}

#[test]
fn op_cvr() {
    op_impl("-47.8 cvr", &[-47.8]);
    op_impl("520 cvr", &[520.0]);
}

#[test]
fn op_div() {
    op_impl("3 2 div", &[1.5]);
    op_impl("4 2 div", &[2.0]);
}

#[test]
fn op_exp() {
    op_impl("9 0.5 exp", &[3.0]);
    op_impl("-9 -1 exp", &[-0.11111111]);
}

#[test]
fn op_floor() {
    op_impl("3.2 floor", &[3.0]);
    op_impl("-4.8 floor", &[-5.0]);
    op_impl("99 floor", &[99.0]);
}

#[test]
fn op_idiv() {
    op_impl("3 2 idiv", &[1.0]);
    op_impl("4 2 idiv", &[2.0]);
    op_impl("-5 2 idiv", &[-2.0]);
}

#[test]
fn op_ln() {
    op_impl("10 ln", &[LN_10]);
    op_impl("100 ln", &[4.6051702]);
}

#[test]
fn op_log() {
    op_impl("10 log", &[1.0]);
    op_impl("100 log", &[2.0]);
}

#[test]
fn op_mod() {
    op_impl("5 3 mod", &[2.0]);
    op_impl("5 2 mod", &[1.0]);
    op_impl("-5 3 mod", &[-2.0]);
}

#[test]
fn op_mul() {
    op_impl("5 3 mul", &[15.0]);
    op_impl("-2 6 mul", &[-12.0]);
}

#[test]
fn op_neg() {
    op_impl("4.5 neg", &[-4.5]);
    op_impl("-3 neg", &[3.0]);
}

#[test]
fn op_round() {
    op_impl("3.2 round", &[3.0]);
    op_impl("6.5 round", &[7.0]);
    op_impl("-4.8 round", &[-5.0]);
    // TODO: This rounding doesn't match the PS spec.
    // op_impl("-6.5 round", &[-6.0]);
    op_impl("99 round", &[99.0]);
}

#[test]
fn op_sin() {
    op_impl("0.0 sin", &[0.0]);
    op_impl("90.0 sin", &[1.0]);
}

#[test]
fn op_sqrt() {
    op_impl("100 sqrt", &[10.0]);
}

#[test]
fn op_sub() {
    op_impl("3 4 sub", &[-1.0]);
    op_impl("6 0 sub", &[6.0]);
}

#[test]
fn op_truncate() {
    op_impl("3.2 truncate", &[3.0]);
    op_impl("-4.8 truncate", &[-4.0]);
    op_impl("99 truncate", &[99.0]);
}

#[test]
fn op_and() {
    op_impl("true true and", &[1.0]);
    op_impl("true false and", &[0.0]);
    op_impl("false true and", &[0.0]);
    op_impl("false false and", &[0.0]);
    op_impl("99 1 and", &[1.0]);
    op_impl("52 7 and", &[4.0]);
}

#[test]
fn op_bitshift() {
    op_impl("7 3 bitshift", &[56.0]);
    op_impl("142 -3 bitshift", &[17.0]);
}

#[test]
fn op_eq() {
    op_impl("4.0 4 eq", &[1.0]);
    op_impl("-2.0 -3 eq", &[0.0]);
}

#[test]
fn op_false() {
    op_impl("false", &[0.0]);
}

#[test]
fn op_ge() {
    op_impl("4.2 4 ge", &[1.0]);
    op_impl("4.2 4.2 ge", &[1.0]);
    op_impl("4.2 6 ge", &[0.0]);
}

#[test]
fn op_gt() {
    op_impl("4.2 4 gt", &[1.0]);
    op_impl("4.2 4.2 gt", &[0.0]);
    op_impl("4.2 6 gt", &[0.0]);
}

#[test]
fn op_le() {
    op_impl("4.2 4 le", &[0.0]);
    op_impl("4.2 4.2 le", &[1.0]);
    op_impl("4.2 6 le", &[1.0]);
}

#[test]
fn op_lt() {
    op_impl("4.2 4 lt", &[0.0]);
    op_impl("4.2 4.2 lt", &[0.0]);
    op_impl("4.2 6 lt", &[1.0]);
}

#[test]
fn op_ne() {
    op_impl("3.0 3 ne", &[0.0]);
    op_impl("3.0 3.0 ne", &[0.0]);
    op_impl("3.0 3.1 ne", &[1.0]);
}

#[test]
fn op_not() {
    op_impl("true not", &[0.0]);
    op_impl("false not", &[1.0]);
    op_impl("52 not", &[-53.0]);
}

#[test]
fn op_or() {
    op_impl("true true or", &[1.0]);
    op_impl("true false or", &[1.0]);
    op_impl("false true or", &[1.0]);
    op_impl("false false or", &[0.0]);
    op_impl("17 5 or", &[21.0]);
}

#[test]
fn op_xor() {
    op_impl("true true xor", &[0.0]);
    op_impl("true false xor", &[1.0]);
    op_impl("false true xor", &[1.0]);
    op_impl("false false xor", &[0.0]);
    op_impl("7 3 xor", &[4.0]);
    op_impl("12 3 xor", &[15.0]);
}

#[test]
fn op_if() {
    op_impl("true { 1.0 } if", &[1.0]);
    op_impl("false { 1.0 } if", &[]);
}

#[test]
fn op_ifelse() {
    op_impl("true { 1.0 } { 2.0 } ifelse", &[1.0]);
    op_impl("false { 1.0 } { 2.0 } ifelse", &[2.0]);
}

#[test]
fn op_copy() {
    op_impl("1 2 3 2 copy", &[1.0, 2.0, 3.0, 2.0, 3.0]);
    op_impl("1 2 3 0 copy", &[1.0, 2.0, 3.0]);
}

#[test]
fn op_dup() {
    op_impl("1 2 3 dup", &[1.0, 2.0, 3.0, 3.0]);
}

#[test]
fn op_exch() {
    op_impl("1 2 3 exch", &[1.0, 3.0, 2.0]);
}

#[test]
fn op_index() {
    op_impl("1 2 3 4 0 index", &[1.0, 2.0, 3.0, 4.0, 4.0]);
    op_impl("1 2 3 4 3 index", &[1.0, 2.0, 3.0, 4.0, 1.0]);
}

#[test]
fn op_pop() {
    op_impl("1 2 3 pop", &[1.0, 2.0]);
}

#[test]
fn op_roll() {
    op_impl("1 2 3 3 -1 roll", &[2.0, 3.0, 1.0]);
    op_impl("1 2 3 3 1 roll", &[3.0, 1.0, 2.0]);
    op_impl("1 2 3 3 0 roll", &[1.0, 2.0, 3.0]);
    op_impl("1 2 3 3 5 roll", &[2.0, 3.0, 1.0]);
    op_impl("0 2 roll", &[]);
    op_impl(
        "1 2 3 4 5 6 7 5 2 roll",
        &[1.0, 2.0, 6.0, 7.0, 3.0, 4.0, 5.0],
    );
}

#[test]
fn domain() {
    let procedure = parse_procedure(b"{  }").unwrap();

    let type4 = Function(Arc::new(Repr {
        domain: vec![
            Interval {
                min: -5.0,
                max: 5.0
            };
            3
        ],
        range: None,
        num_outputs: 3,
        function_type: FunctionType::Type4(Type4 { program: procedure }),
    }));

    let res = type4.eval_one(&[-10.0, -2.0, 6.0]).unwrap();

    assert_eq!(res.as_slice(), &[-5.0, -2.0, 5.0]);
}
