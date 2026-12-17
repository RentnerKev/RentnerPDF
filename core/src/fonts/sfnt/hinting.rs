//! The TrueType bytecode used to assemble hint-dependent font outlines.

use std::{collections::BTreeMap, fmt, sync::Arc};

use super::fixed::{F26Dot6, Fixed, Point};
use super::read::read;
use super::{FontRef, Tag};

mod graphics;
mod point_ops;
mod signatures;

use graphics::{Graphics, HintPoint, ON_CURVE, Round, Vector, grid, mul_div};

#[cfg(test)]
mod reference_tests;
#[cfg(test)]
mod tests;

pub(super) const WORK_LIMIT: usize = 1 << 20;
const MAX_CALL_DEPTH: usize = 32;
const MAX_STACK: usize = 16384;
const MAX_DEFINITIONS: usize = 4096;
const MAX_PROGRAM_BYTES: usize = 1 << 20;

/// Prepared instructions of a TrueType font at the PDF interpreter's size.
/// Each glyph starts with an independent copy of the prepared state.
pub struct Hinting {
    state: State,
}

#[derive(Clone)]
struct State {
    ppem: i32,
    scale: Fixed,
    axis_count: Option<usize>,
    stack_limit: usize,
    graphics: Graphics,
    storage: Vec<i32>,
    cvt: Vec<i32>,
    twilight: Vec<HintPoint>,
    definitions: Arc<Definitions>,
}

#[derive(Clone, Default)]
struct Definitions {
    functions: BTreeMap<usize, Arc<[u8]>>,
    instructions: BTreeMap<u8, Arc<[u8]>>,
}

/// A font program was malformed or exceeded the interpreter limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintError {
    /// An operand, offset or instruction was invalid.
    InvalidProgram,
    /// The stack, execution, or recursion limit was reached.
    Limit,
    /// No instruction is defined for the opcode.
    UnknownInstruction(u8),
}

impl fmt::Display for HintError {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProgram => fmt.write_str("invalid TrueType instruction data"),
            Self::Limit => fmt.write_str("TrueType instruction limit exceeded"),
            Self::UnknownInstruction(opcode) => {
                write!(fmt, "unknown TrueType instruction {opcode:#04x}")
            }
        }
    }
}

type Result<T> = std::result::Result<T, HintError>;
use HintError::{InvalidProgram, Limit};

impl Hinting {
    /// Prepare a font that requires TrueType instructions to draw correctly.
    pub fn for_pdf(font: &FontRef<'_>, ppem: f32) -> Option<Self> {
        signatures::requires_instructions(font)
            .then(|| Self::prepare(font, ppem).ok())
            .flatten()
    }

    fn prepare(font: &FontRef<'_>, ppem: f32) -> Result<Self> {
        let maxp = font.table_data(Tag::new(b"maxp")).ok_or(InvalidProgram)?;
        if read::<u32>(maxp, 0) != Some(0x0001_0000) {
            return Err(InvalidProgram);
        }
        let limit = |offset| {
            read::<u16>(maxp, offset)
                .map(usize::from)
                .ok_or(InvalidProgram)
        };
        let units_per_em = font.head().map_err(|_| InvalidProgram)?.units_per_em();
        if units_per_em == 0 || !ppem.is_finite() || !(1.0..=32767.0).contains(&ppem) {
            return Err(InvalidProgram);
        }
        let scale =
            Fixed::from_bits((ppem * 64.0) as i32) / Fixed::from_bits(i32::from(units_per_em));
        let table = |tag| font.table_data(Tag::new(tag)).unwrap_or_default();
        let data = table(b"cvt ");
        if data.len() > MAX_PROGRAM_BYTES {
            return Err(Limit);
        }
        let cvt = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&word| (Fixed::from_bits(i32::from(i16::from_be_bytes(word))) * scale).to_bits())
            .collect();

        let mut state = State {
            ppem: ppem.round() as i32,
            scale,
            axis_count: font.fvar().map(|fvar| usize::from(fvar.axis_count())),
            stack_limit: limit(24)?.clamp(64, MAX_STACK),
            graphics: Graphics::default(),
            storage: vec![0; limit(18)?],
            cvt,
            twilight: vec![HintPoint::default(); limit(16)? + 4],
            definitions: Arc::new(Definitions::default()),
        };
        let mut work = WORK_LIMIT;
        Machine::new(&mut state, &mut [], &[], &mut work).execute(table(b"fpgm"), 0)?;
        state.graphics = Graphics::default();
        Machine::new(&mut state, &mut [], &[], &mut work).execute(table(b"prep"), 0)?;
        // Glyphs start with the settings of the size program, unless it asks for the default
        // ones. Vectors, zones, reference points and the rounding mode are always reset.
        let graphics = std::mem::take(&mut state.graphics);
        state.graphics = if graphics.instructions & 2 == 0 {
            Graphics {
                freedom: Vector::X,
                projection: Vector::X,
                dual: Vector::X,
                zones: [1; 3],
                reference: [0; 3],
                repeat: 1,
                round: Round::Grid,
                ..graphics
            }
        } else {
            Graphics {
                instructions: graphics.instructions,
                ..Graphics::default()
            }
        };
        Ok(Self { state })
    }

    pub(super) fn set_size(&self) -> Fixed {
        self.state.scale
    }

    pub(super) fn execute_outline(
        &self,
        program: &[u8],
        points: &mut [Point<F26Dot6>],
        flags: &mut [u8],
        contours: &[u16],
        work: &mut usize,
    ) -> Result<()> {
        if points.len() != flags.len() || points.len() < 4 {
            return Err(InvalidProgram);
        }
        if self.state.graphics.instructions & 1 != 0 {
            return Ok(());
        }
        let start = points.len() - 4;
        // The horizontal and vertical metric points are snapped independently
        // before any instructions run. Their originals keep the input values.
        let mut state = self.state.clone();
        let mut zone: Vec<HintPoint> = points
            .iter()
            .zip(flags.iter())
            .map(|(&pt, &flag)| {
                let pt = pt.map(F26Dot6::to_bits);
                HintPoint {
                    current: pt,
                    original: pt,
                    flags: flag & ON_CURVE,
                }
            })
            .collect();
        for point in &mut zone[start..] {
            point.current = point.current.map(grid);
        }
        Machine::new(&mut state, &mut zone, contours, work).execute(program, 0)?;
        for ((point, flag), value) in points.iter_mut().zip(flags).zip(zone) {
            *point = value.current.map(F26Dot6::from_bits);
            *flag = (*flag & !ON_CURVE) | (value.flags & ON_CURVE);
        }
        Ok(())
    }
}

struct Machine<'a> {
    state: &'a mut State,
    glyph: &'a mut [HintPoint],
    contours: &'a [u16],
    work: &'a mut usize,
    stack: Vec<i32>,
}

impl<'a> Machine<'a> {
    fn new(
        state: &'a mut State,
        glyph: &'a mut [HintPoint],
        contours: &'a [u16],
        work: &'a mut usize,
    ) -> Self {
        Self {
            state,
            glyph,
            contours,
            work,
            stack: Vec::new(),
        }
    }

    fn charge(&mut self, work: usize) -> Result<()> {
        *self.work = self.work.checked_sub(work).ok_or(Limit)?;
        Ok(())
    }

    fn pop(&mut self) -> Result<i32> {
        self.stack.pop().ok_or(InvalidProgram)
    }

    fn index(&mut self) -> Result<usize> {
        usize::try_from(self.pop()?).map_err(|_| InvalidProgram)
    }

    fn push(&mut self, value: i32) -> Result<()> {
        if self.stack.len() >= self.state.stack_limit {
            return Err(Limit);
        }
        self.stack.push(value);
        Ok(())
    }

    fn binary(&mut self, operation: impl FnOnce(i32, i32) -> i32) -> Result<()> {
        let rhs = self.pop()?;
        let lhs = self.pop()?;
        self.push(operation(lhs, rhs))
    }

    fn unary(&mut self, operation: impl FnOnce(i32) -> i32) -> Result<()> {
        let value = self.pop()?;
        self.push(operation(value))
    }

    fn execute(&mut self, program: &[u8], depth: usize) -> Result<()> {
        if program.len() > MAX_PROGRAM_BYTES || depth > MAX_CALL_DEPTH {
            return Err(Limit);
        }
        let mut pc = 0;
        while pc < program.len() {
            self.charge(1)?;
            let start = pc;
            let opcode = program[pc];
            pc += 1;
            if let Some((count, words)) = push_operands(opcode, program, &mut pc)? {
                self.charge(count)?;
                for _ in 0..count {
                    let value = if words {
                        let value = read::<i16>(program, pc).ok_or(InvalidProgram)?;
                        pc += 2;
                        i32::from(value)
                    } else {
                        let value = *program.get(pc).ok_or(InvalidProgram)?;
                        pc += 1;
                        i32::from(value)
                    };
                    self.push(value)?;
                }
                continue;
            }

            match opcode {
                0x00..=0x05 => {
                    let vector = if opcode & 1 == 0 {
                        Vector::Y
                    } else {
                        Vector::X
                    };
                    if opcode < 4 {
                        self.state.graphics.projection = vector;
                        self.state.graphics.dual = vector;
                    }
                    if !(2..4).contains(&opcode) {
                        self.state.graphics.freedom = vector;
                    }
                }
                0x06..=0x09 | 0x86..=0x87 => self.line_vector(opcode)?,
                0x0A | 0x0B => {
                    let y = self.pop()? as i16;
                    let x = self.pop()? as i16;
                    let vector = Vector::unit(i32::from(x), i32::from(y), false);
                    if opcode == 0x0A {
                        self.state.graphics.projection = vector;
                        self.state.graphics.dual = vector;
                    } else {
                        self.state.graphics.freedom = vector;
                    }
                }
                0x0C | 0x0D => {
                    let vector = if opcode == 0x0C {
                        self.state.graphics.projection
                    } else {
                        self.state.graphics.freedom
                    };
                    self.push(vector.0)?;
                    self.push(vector.1)?;
                }
                0x0E => self.state.graphics.freedom = self.state.graphics.projection,
                0x10..=0x12 => {
                    self.state.graphics.reference[usize::from(opcode - 0x10)] = self.index()?
                }
                0x13..=0x16 => {
                    let zone = self.index()?;
                    if zone > 1 {
                        return Err(InvalidProgram);
                    }
                    if opcode == 0x16 {
                        self.state.graphics.zones = [zone as u8; 3];
                    } else {
                        self.state.graphics.zones[usize::from(opcode - 0x13)] = zone as u8;
                    }
                }
                0x17 => self.state.graphics.repeat = self.index()?,
                0x18 => self.state.graphics.round = Round::Grid,
                0x19 => self.state.graphics.round = Round::Half,
                0x1A => self.state.graphics.minimum = self.pop()?,
                0x1B => pc = self.conditional_end(program, pc, false)?,
                0x1C | 0x78 | 0x79 => {
                    let jump = opcode == 0x1C || (self.pop()? != 0) == (opcode == 0x78);
                    let offset = self.pop()?;
                    if jump {
                        pc = start
                            .checked_add_signed(offset as isize)
                            .filter(|&address| address <= program.len())
                            .ok_or(InvalidProgram)?;
                    }
                }
                0x1D => self.state.graphics.cvt_cut_in = self.pop()?,
                0x1E => self.state.graphics.single_cut_in = self.pop()?,
                0x1F => {
                    let width = Fixed::from_bits(self.pop()?) * self.state.scale;
                    self.state.graphics.single_width = width.to_bits();
                }
                0x20 => self.push(*self.stack.last().ok_or(InvalidProgram)?)?,
                0x21 => {
                    self.pop()?;
                }
                0x22 => self.stack.clear(),
                0x23 => {
                    let top = self.pop()?;
                    let next = self.pop()?;
                    self.push(top)?;
                    self.push(next)?;
                }
                0x24 => self.push(self.stack.len() as i32)?,
                0x25 | 0x26 => {
                    let index = self.index()?;
                    let at = self
                        .stack
                        .len()
                        .checked_sub(index)
                        .filter(|&at| at < self.stack.len())
                        .ok_or(InvalidProgram)?;
                    let value = if opcode == 0x25 {
                        self.stack[at]
                    } else {
                        self.stack.remove(at)
                    };
                    self.push(value)?;
                }
                0x2A | 0x2B => {
                    let function = self.index()?;
                    let count = if opcode == 0x2A { self.index()? } else { 1 };
                    self.charge(count)?;
                    let definition = self
                        .state
                        .definitions
                        .functions
                        .get(&function)
                        .cloned()
                        .ok_or(InvalidProgram)?;
                    for _ in 0..count {
                        self.execute(&definition, depth + 1)?;
                    }
                }
                0x2C | 0x89 => {
                    let id = self.index()?;
                    let close = self.end_definition(program, pc)?;
                    let definition = Arc::from(&program[pc..close]);
                    let defs = Arc::make_mut(&mut self.state.definitions);
                    if id > u16::MAX as usize || defs.functions.len() >= MAX_DEFINITIONS {
                        return Err(Limit);
                    }
                    if opcode == 0x2C {
                        defs.functions.insert(id, definition);
                    } else {
                        defs.instructions
                            .insert(u8::try_from(id).map_err(|_| InvalidProgram)?, definition);
                    }
                    pc = close + 1;
                }
                0x2D => return Err(InvalidProgram),
                0x3D => self.state.graphics.round = Round::Double,
                0x42 | 0x44 | 0x70 => {
                    let mut value = self.pop()?;
                    let index = self.index()?;
                    if opcode == 0x70 {
                        value = (Fixed::from_bits(value) * self.state.scale).to_bits();
                    }
                    let data = if opcode == 0x42 {
                        &mut self.state.storage
                    } else {
                        &mut self.state.cvt
                    };
                    *data.get_mut(index).ok_or(InvalidProgram)? = value;
                }
                0x43 | 0x45 => {
                    let index = self.index()?;
                    let data = if opcode == 0x43 {
                        &self.state.storage
                    } else {
                        &self.state.cvt
                    };
                    self.push(*data.get(index).ok_or(InvalidProgram)?)?;
                }
                0x4B | 0x4C => self.push(self.state.ppem)?,
                0x4D | 0x4E => self.state.graphics.auto_flip = opcode == 0x4D,
                0x4F => {
                    self.pop()?;
                }
                0x50 => self.binary(|a, b| i32::from(a < b))?,
                0x51 => self.binary(|a, b| i32::from(a <= b))?,
                0x52 => self.binary(|a, b| i32::from(a > b))?,
                0x53 => self.binary(|a, b| i32::from(a >= b))?,
                0x54 => self.binary(|a, b| i32::from(a == b))?,
                0x55 => self.binary(|a, b| i32::from(a != b))?,
                0x56 | 0x57 => {
                    // Values between whole pixels, as of other rounding modes, are neither.
                    let round = self.state.graphics.round;
                    let remainder = if opcode == 0x56 { 64 } else { 0 };
                    self.unary(|a| i32::from(round.apply(a) & 127 == remainder))?;
                }
                0x58 => {
                    if self.pop()? == 0 {
                        pc = self.conditional_end(program, pc, true)?;
                    }
                }
                0x59 => {}
                0x5A => self.binary(|a, b| i32::from(a != 0 && b != 0))?,
                0x5B => self.binary(|a, b| i32::from(a != 0 || b != 0))?,
                0x5C => self.unary(|a| i32::from(a == 0))?,
                0x5E => self.state.graphics.delta_base = self.pop()?,
                0x5F => {
                    self.state.graphics.delta_shift = u8::try_from(self.pop()?)
                        .ok()
                        .filter(|&shift| shift <= 6)
                        .ok_or(InvalidProgram)?
                }
                0x60 => self.binary(i32::wrapping_add)?,
                0x61 => self.binary(i32::wrapping_sub)?,
                0x62 => {
                    let denominator = self.pop()?;
                    let numerator = self.pop()?;
                    if denominator == 0 {
                        return Err(InvalidProgram);
                    }
                    self.push((i64::from(numerator) * 64 / i64::from(denominator)) as i32)?;
                }
                0x63 => self.binary(|a, b| mul_div(a, b, 64))?,
                0x64 => self.unary(i32::wrapping_abs)?,
                0x65 => self.unary(i32::wrapping_neg)?,
                0x66 => self.unary(|a| a & !63)?,
                0x67 => self.unary(|a| a.wrapping_add(63) & !63)?,
                0x68..=0x6B => {
                    let round = self.state.graphics.round;
                    self.unary(|a| round.apply(a))?;
                }
                0x6C..=0x6F => {
                    if self.stack.is_empty() {
                        return Err(InvalidProgram);
                    }
                }
                0x76 | 0x77 => {
                    self.state.graphics.round = Round::super_round(self.pop()?, opcode == 0x77)
                }
                0x7A => self.state.graphics.round = Round::Off,
                0x7C => self.state.graphics.round = Round::Up,
                0x7D => self.state.graphics.round = Round::Down,
                0x7E | 0x7F | 0x85 | 0x8D => {
                    self.pop()?;
                }
                0x88 => {
                    let mask = self.pop()?;
                    let version = if mask & 1 != 0 { 42 } else { 0 };
                    let variable = if mask & 8 != 0 && self.state.axis_count.is_some() {
                        1 << 10
                    } else {
                        0
                    };
                    self.push(version | variable)?;
                }
                0x8A => {
                    let index = self.stack.len().checked_sub(3).ok_or(InvalidProgram)?;
                    self.stack[index..].rotate_left(1);
                }
                0x8B => self.binary(i32::max)?,
                0x8C => self.binary(i32::min)?,
                0x8E => {
                    let which = self.pop()?;
                    let value = self.pop()?;
                    if (1..=3).contains(&which) {
                        let mask = 1u8 << (which - 1);
                        if value == i32::from(mask) {
                            self.state.graphics.instructions |= mask;
                        } else if value == 0 {
                            self.state.graphics.instructions &= !mask;
                        }
                    }
                }
                0x91 if self.state.axis_count.is_some() => {
                    let count = self.state.axis_count.unwrap_or_default();
                    self.charge(count)?;
                    for _ in 0..count {
                        self.push(0)?;
                    }
                }
                0x92 if self.state.axis_count.is_some() => self.push(17)?,
                0x0F
                | 0x27
                | 0x29
                | 0x2E..=0x3C
                | 0x3E..=0x3F
                | 0x46..=0x4A
                | 0x5D
                | 0x71..=0x75
                | 0x80..=0x82
                | 0xC0..=0xFF => self.point_instruction(opcode)?,
                _ => {
                    let program = self
                        .state
                        .definitions
                        .instructions
                        .get(&opcode)
                        .cloned()
                        .ok_or(HintError::UnknownInstruction(opcode))?;
                    self.execute(&program, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    fn conditional_end(
        &mut self,
        program: &[u8],
        mut pc: usize,
        allow_else: bool,
    ) -> Result<usize> {
        let mut nested = 0;
        while let Some(&opcode) = program.get(pc) {
            self.charge(1)?;
            pc += 1;
            if matches!(opcode, 0x1B | 0x59) && nested == 0 && (allow_else || opcode == 0x59) {
                return Ok(pc);
            }
            if opcode == 0x58 {
                nested += 1;
            }
            if opcode == 0x59 {
                nested -= 1;
            }
            skip_operands(opcode, program, &mut pc)?;
        }
        Err(InvalidProgram)
    }

    fn end_definition(&mut self, program: &[u8], mut pc: usize) -> Result<usize> {
        while let Some(&opcode) = program.get(pc) {
            self.charge(1)?;
            match opcode {
                0x2D => return Ok(pc),
                0x2C | 0x89 => return Err(InvalidProgram),
                _ => {}
            }
            pc += 1;
            skip_operands(opcode, program, &mut pc)?;
        }
        Err(InvalidProgram)
    }
}

fn push_operands(opcode: u8, program: &[u8], pc: &mut usize) -> Result<Option<(usize, bool)>> {
    let count = match opcode {
        0x40 | 0x41 => {
            let count = usize::from(*program.get(*pc).ok_or(InvalidProgram)?);
            *pc += 1;
            count
        }
        0xB0..=0xBF => usize::from(opcode & 7) + 1,
        _ => return Ok(None),
    };
    Ok(Some((count, opcode == 0x41 || opcode >= 0xB8)))
}

fn skip_operands(opcode: u8, program: &[u8], pc: &mut usize) -> Result<()> {
    if let Some((count, words)) = push_operands(opcode, program, pc)? {
        *pc += count * (if words { 2 } else { 1 });
        if *pc > program.len() {
            return Err(InvalidProgram);
        }
    }
    Ok(())
}
