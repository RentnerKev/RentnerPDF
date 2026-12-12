#![allow(
    clippy::unwrap_used,
    reason = "the fixture instruction programs must execute"
)]

use super::*;

fn state() -> State {
    State {
        ppem: 16,
        scale: Fixed::ONE,
        axis_count: None,
        stack_limit: 64,
        graphics: Graphics::default(),
        storage: vec![0; 8],
        cvt: vec![0, 120],
        twilight: vec![HintPoint::default(); 4],
        definitions: Arc::new(Definitions::default()),
    }
}

#[test]
fn function_and_conditional_decode_push_operands() {
    let instructions = [
        0xB0, 1, 0x2C, // FDEF 1
        0xB0, 0, 0x58, // IF false
        0xB1, 0x2D, 0x59, // Skipped operands include ENDF and EIF.
        0x1B, 0xB0, 29, 0x59, // ELSE push 29
        0x2D, 0xB0, 1, 0x2B, // ENDF; CALL 1
    ];
    let mut font = state();
    let mut budget = 500;
    let mut machine = Machine::new(&mut font, &mut [], &[], &mut budget);
    machine.execute(&instructions, 0).unwrap();
    assert_eq!(machine.stack, [29]);
}

#[test]
fn moves_reference_and_interpolates_untouched_point() {
    let hint = Hinting { state: state() };
    let mut points =
        [0, 40, 100, 0, 0, 0, 0].map(|x| Point::new(F26Dot6::from_bits(x), F26Dot6::ZERO));
    let mut flags = [ON_CURVE; 7];
    let instructions = [
        0xB0, 0, 0x2E, // Touch point 0.
        0xB0, 2, 0x2F, // Round point 2 to 128.
        0x31, // Interpolate x coordinates.
    ];
    hint.execute_outline(&instructions, &mut points, &mut flags, &[2], &mut 500)
        .unwrap();
    let x = points[..3]
        .iter()
        .map(|pt| pt.x.to_bits())
        .collect::<Vec<_>>();
    assert_eq!(x, [0, 51, 128]);
}

#[test]
fn execution_is_bounded_even_if_program_loops() {
    // At byte 3, JMPR jumps back to byte 0.
    let instructions = [0xB8, 0xFF, 0xFD, 0x1C];
    let mut budget = 32;
    let mut font = state();
    let mut machine = Machine::new(&mut font, &mut [], &[], &mut budget);
    assert_eq!(machine.execute(&instructions, 0), Err(HintError::Limit));
}
