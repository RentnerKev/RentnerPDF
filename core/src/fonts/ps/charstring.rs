//! The evaluation of Type 1 and Type 2 (CFF) charstrings into outlines, as
//! read-fonts evaluates them after FreeType's `psintrp.c`.

use super::Error;
use super::blend::BlendState;
use super::cursor::Cursor;
use super::fixed::{Fixed, Matrix};
use super::num;
use super::stack::Stack;
use super::transform::Transform;
use crate::fonts::pen::OutlinePen;

/// Subroutine calls and accented characters nest at most this deep.
const NESTING_DEPTH_LIMIT: u32 = 10;
/// Bound the total operands and operators expanded by one glyph's charstring.
const CHARSTRING_WORK_LIMIT: usize = 1 << 20;

/// The font that a charstring belongs to: its kind and the charstrings it
/// can call.
pub(crate) trait Context {
    /// Whether the charstrings are Type 1 rather than Type 2.
    fn is_type1(&self) -> bool;

    /// The charstrings of the base and the accent of `seac`.
    fn seac_components(&self, base_code: i32, accent_code: i32) -> Result<[&[u8]; 2], Error>;

    /// The global subroutine with the number that the charstring states.
    fn global_subr(&self, index: i32) -> Result<&[u8], Error>;

    /// The local subroutine with the number that the charstring states.
    fn subr(&self, index: i32) -> Result<&[u8], Error>;

    /// The weight vector of a multiple master font.
    fn weight_vector(&self) -> &[Fixed] {
        &[]
    }
}

/// Receives the path of an evaluated charstring.
pub(crate) trait CommandSink {
    fn move_to(&mut self, x: Fixed, y: Fixed);
    fn line_to(&mut self, x: Fixed, y: Fixed);
    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed);
    fn close(&mut self);
    /// Called after a charstring was evaluated without an error.
    fn finish(&mut self) {}
}

/// Draws a charstring with a transform to a pen; returns the advance width
/// in font units if the charstring states one.
pub(crate) fn draw(
    context: &dyn Context,
    charstring: &[u8],
    transform: Transform,
    blend: Option<BlendState<'_>>,
    pen: &mut impl OutlinePen,
) -> Result<Option<Fixed>, Error> {
    let mut pen_sink = PenSink(pen);
    let mut filter = NopFilterSink::new(&mut pen_sink);
    let mut sink = TransformSink::new(&mut filter, transform);
    evaluate(context, charstring, blend, &mut sink)
}

/// Evaluates a charstring and sends its path to `sink`; returns the advance
/// width if the charstring states one.
pub(crate) fn evaluate(
    context: &dyn Context,
    charstring: &[u8],
    blend: Option<BlendState<'_>>,
    sink: &mut impl CommandSink,
) -> Result<Option<Fixed>, Error> {
    let mut evaluator = Evaluator::new(context, blend, sink);
    evaluator.evaluate(charstring)?;
    let width = evaluator.have_read_width.then_some(evaluator.wx);
    sink.finish();
    Ok(width)
}

/// How `seac` was invoked.
#[derive(PartialEq)]
enum SeacMode {
    /// By the Type 1 `seac` operator.
    Explicit,
    /// By `endchar` with four extra operands (Type 2).
    Implicit,
}

/// How the coordinates of a curve point are read from the stack.
#[derive(Copy, Clone)]
enum PointMode {
    DxDy,
    XDy,
    DxY,
    DxInitialY,
    DLargerCoordDist,
    DxMaybeDy(bool),
    MaybeDxDy(bool),
}

/// A charstring operator.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Operator {
    HStem,
    VStem,
    VMoveTo,
    RLineTo,
    HLineTo,
    VLineTo,
    RrCurveTo,
    CallSubr,
    Return,
    Hsbw,
    EndChar,
    VariationStoreIndex,
    Blend,
    HStemHm,
    HintMask,
    CntrMask,
    RMoveTo,
    HMoveTo,
    VStemHm,
    RCurveLine,
    RLineCurve,
    VvCurveTo,
    HhCurveTo,
    CallGsubr,
    VhCurveTo,
    HvCurveTo,
    DotSection,
    VStem3,
    HStem3,
    Seac,
    Sbw,
    Div,
    CallOtherSubr,
    Pop,
    SetCurrentPoint,
    HFlex,
    Flex,
    HFlex1,
    Flex1,
}

impl Operator {
    /// The operator of `b0` (and the byte after an escape); `None` for
    /// unknown operators and an escape at the end.
    fn read(cursor: &mut Cursor<'_>, b0: u8) -> Option<Self> {
        use Operator::*;
        const ESCAPE: u8 = 12;
        if b0 == ESCAPE {
            return Some(match cursor.read::<u8>().ok()? {
                0 => DotSection,
                1 => VStem3,
                2 => HStem3,
                6 => Seac,
                7 => Sbw,
                12 => Div,
                16 => CallOtherSubr,
                17 => Pop,
                33 => SetCurrentPoint,
                34 => HFlex,
                35 => Flex,
                36 => HFlex1,
                37 => Flex1,
                _ => return None,
            });
        }
        Some(match b0 {
            1 => HStem,
            3 => VStem,
            4 => VMoveTo,
            5 => RLineTo,
            6 => HLineTo,
            7 => VLineTo,
            8 => RrCurveTo,
            10 => CallSubr,
            11 => Return,
            13 => Hsbw,
            14 => EndChar,
            15 => VariationStoreIndex,
            16 => Blend,
            18 => HStemHm,
            19 => HintMask,
            20 => CntrMask,
            21 => RMoveTo,
            22 => HMoveTo,
            23 => VStemHm,
            24 => RCurveLine,
            25 => RLineCurve,
            26 => VvCurveTo,
            27 => HhCurveTo,
            29 => CallGsubr,
            30 => VhCurveTo,
            31 => HvCurveTo,
            _ => return None,
        })
    }
}

/// The state of an evaluation, across subroutine calls.
struct Evaluator<'a, S> {
    context: &'a dyn Context,
    blend: Option<BlendState<'a>>,
    is_type1: bool,
    sink: &'a mut S,
    is_open: bool,
    /// Between the start and the end of a Type 1 flex, moves only collect
    /// the flex vectors on the stack.
    is_flexing: bool,
    /// Whether an operator that may state the width was seen.
    seen_width_command: bool,
    /// Whether the width was read.
    have_read_width: bool,
    stem_count: usize,
    x: Fixed,
    y: Fixed,
    /// The x side bearing (Type 1).
    sbx: Fixed,
    /// The advance width.
    wx: Fixed,
    stack: Stack,
    stack_ix: usize,
    in_seac: bool,
    steps_left: usize,
}

impl<'a, S: CommandSink> Evaluator<'a, S> {
    fn new(context: &'a dyn Context, blend: Option<BlendState<'a>>, sink: &'a mut S) -> Self {
        Self {
            context,
            blend,
            is_type1: context.is_type1(),
            sink,
            is_open: false,
            is_flexing: false,
            seen_width_command: false,
            have_read_width: false,
            stem_count: 0,
            x: Fixed::ZERO,
            y: Fixed::ZERO,
            sbx: Fixed::ZERO,
            wx: Fixed::ZERO,
            stack: Stack::new(),
            stack_ix: 0,
            in_seac: false,
            steps_left: CHARSTRING_WORK_LIMIT,
        }
    }

    fn evaluate(&mut self, charstring: &[u8]) -> Result<(), Error> {
        let seen_endchar = self.evaluate_impl(charstring, 0)?;
        if !self.is_type1 && !seen_endchar {
            // FreeType simulates an endchar for CFF charstrings that lack one.
            self.evaluate_operator(Operator::EndChar, &mut Cursor::new(&[]), 0)?;
        }
        if self.is_open {
            self.sink.close();
        }
        Ok(())
    }

    /// Evaluates a charstring or subroutine; returns whether it ended with
    /// `endchar`.
    fn evaluate_impl(&mut self, charstring: &[u8], nesting_depth: u32) -> Result<bool, Error> {
        if nesting_depth > NESTING_DEPTH_LIMIT {
            return Err(Error::CharstringNestingDepthLimitExceeded);
        }
        let mut cursor = Cursor::new(charstring);
        let mut seen_endchar = false;
        while cursor.remaining_bytes() != 0 {
            self.steps_left = self
                .steps_left
                .checked_sub(1)
                .ok_or(Error::CharstringWorkLimitExceeded)?;
            let b0 = cursor.read::<u8>()?;
            match b0 {
                28 | 32..=254 => self.stack.push(num::parse_int(&mut cursor, b0)?)?,
                255 => {
                    let value = cursor.read::<i32>()?;
                    if self.is_type1 {
                        // An integer in Type 1.
                        self.stack.push(value)?;
                    } else {
                        // 16.16 fixed-point in Type 2.
                        self.stack.push(Fixed::from_bits(value))?;
                    }
                }
                // FreeType skips unknown operators and clears the stack.
                _ => match Operator::read(&mut cursor, b0) {
                    Some(operator) => {
                        seen_endchar |= operator == Operator::EndChar;
                        if !self.evaluate_operator(operator, &mut cursor, nesting_depth)? {
                            break;
                        }
                    }
                    None => self.reset_stack(),
                },
            }
        }
        Ok(seen_endchar)
    }

    /// Evaluates an operator; returns whether evaluation goes on.
    fn evaluate_operator(
        &mut self,
        operator: Operator,
        cursor: &mut Cursor<'_>,
        nesting_depth: u32,
    ) -> Result<bool, Error> {
        use Operator::*;
        use PointMode::*;
        match operator {
            // The flex operators always emit their two curves, as FreeType
            // does, whatever the flex depth.
            Flex => {
                self.emit_curves([DxDy; 6])?;
                self.reset_stack();
            }
            HFlex => {
                self.emit_curves([DxY, DxDy, DxY, DxY, DxInitialY, DxY])?;
                self.reset_stack();
            }
            HFlex1 => {
                self.emit_curves([DxDy, DxDy, DxY, DxY, DxDy, DxInitialY])?;
                self.reset_stack();
            }
            Flex1 => {
                self.emit_curves([DxDy, DxDy, DxDy, DxDy, DxDy, DLargerCoordDist])?;
                self.reset_stack();
            }
            VariationStoreIndex => {
                if !self.is_type1 {
                    let blend = self.blend.as_mut().ok_or(Error::MissingBlendState)?;
                    blend.select(self.stack.pop_i32()? as u16)?;
                }
            }
            Blend => {
                if !self.is_type1 {
                    let blend = self.blend.as_ref().ok_or(Error::MissingBlendState)?;
                    self.stack.apply_blend(blend)?;
                }
            }
            Return => return Ok(false),
            EndChar => {
                let stack_len = self.stack.len();
                if (stack_len == 1 || stack_len == 5) && !self.seen_width_command {
                    self.read_width();
                }
                self.seen_width_command = true;
                if stack_len > 1 {
                    self.handle_seac(SeacMode::Implicit, nesting_depth)?;
                }
                return Ok(false);
            }
            HStem | VStem | HStemHm | VStemHm | HintMask | CntrMask => {
                // Unhinted, stems are only counted, for the size of hint
                // masks. An odd operand count starts with the width.
                let len = if self.stack.len_is_odd() && !self.seen_width_command {
                    self.read_width();
                    self.stack.len() - 1
                } else {
                    self.stack.len()
                };
                self.seen_width_command = true;
                self.stem_count += len / 2;
                if matches!(operator, HintMask | CntrMask) {
                    let count = self.stem_count.div_ceil(8);
                    cursor.read_bytes(count)?;
                }
                self.reset_stack();
            }
            RMoveTo => {
                if self.stack.len() > 2 && !self.seen_width_command {
                    self.read_width();
                }
                self.seen_width_command = true;
                if !self.is_flexing {
                    let dy = self.stack.pop_fixed();
                    let dx = self.stack.pop_fixed();
                    self.x += dx;
                    self.y += dy;
                    self.move_to();
                    self.reset_stack();
                }
            }
            HMoveTo | VMoveTo => {
                if self.stack.len() > 1 && !self.seen_width_command {
                    self.read_width();
                }
                self.seen_width_command = true;
                if self.is_flexing {
                    // Complete the flex vector with the other coordinate.
                    self.stack.push(0)?;
                    if operator == VMoveTo {
                        self.stack.exch()?;
                    }
                } else {
                    let delta = self.stack.pop_fixed();
                    if operator == HMoveTo {
                        self.x += delta;
                    } else {
                        self.y += delta;
                    }
                    self.move_to();
                    self.reset_stack();
                }
            }
            RLineTo => {
                let mut i = 0;
                while i < self.stack.len() {
                    let [dx, dy] = self.stack.fixed_array::<2>(i);
                    self.x += dx;
                    self.y += dy;
                    self.emit_line();
                    i += 2;
                }
                self.reset_stack();
            }
            HLineTo | VLineTo => {
                let mut is_x = operator == HLineTo;
                for i in 0..self.stack.len() {
                    let delta = self.stack.get_fixed(i);
                    if is_x {
                        self.x += delta;
                    } else {
                        self.y += delta;
                    }
                    is_x = !is_x;
                    self.emit_line();
                }
                self.reset_stack();
            }
            HhCurveTo | VvCurveTo => {
                let count1 = self.stack.len();
                let count = count1 & !2;
                self.stack_ix = count1 - count;
                while self.stack_ix < count {
                    if (count - self.stack_ix) & 1 != 0 {
                        let delta = self.stack.get_fixed(self.stack_ix);
                        if operator == HhCurveTo {
                            self.y += delta;
                        } else {
                            self.x += delta;
                        }
                        self.stack_ix += 1;
                    }
                    if operator == HhCurveTo {
                        self.emit_curves([DxY, DxDy, DxY])?;
                    } else {
                        self.emit_curves([XDy, DxDy, XDy])?;
                    }
                }
                self.reset_stack();
            }
            HvCurveTo | VhCurveTo => {
                let count1 = self.stack.len();
                let count = count1 & !2;
                let mut is_horizontal = operator == HvCurveTo;
                self.stack_ix = count1 - count;
                while self.stack_ix < count {
                    let do_last_delta = count - self.stack_ix == 5;
                    if is_horizontal {
                        self.emit_curves([DxY, DxDy, MaybeDxDy(do_last_delta)])?;
                    } else {
                        self.emit_curves([XDy, DxDy, DxMaybeDy(do_last_delta)])?;
                    }
                    is_horizontal = !is_horizontal;
                }
                self.reset_stack();
            }
            RrCurveTo | RCurveLine => {
                while self.coords_remaining() >= 6 {
                    self.emit_curves([DxDy; 3])?;
                }
                if operator == RCurveLine {
                    let [dx, dy] = self.stack.fixed_array::<2>(self.stack_ix);
                    self.x += dx;
                    self.y += dy;
                    self.emit_line();
                }
                self.reset_stack();
            }
            RLineCurve => {
                while self.coords_remaining() > 6 {
                    let [dx, dy] = self.stack.fixed_array::<2>(self.stack_ix);
                    self.x += dx;
                    self.y += dy;
                    self.emit_line();
                    self.stack_ix += 2;
                }
                while self.coords_remaining() >= 6 {
                    self.emit_curves([DxDy; 3])?;
                }
                self.reset_stack();
            }
            CallSubr | CallGsubr => {
                let index = self.stack.pop_i32()?;
                let context = self.context;
                let subr = if operator == CallSubr {
                    context.subr(index)?
                } else {
                    context.global_subr(index)?
                };
                self.evaluate_impl(subr, nesting_depth + 1)?;
            }
            // Sets the side bearing and the width (Type 1).
            Hsbw => {
                if self.is_type1 {
                    let [sbx, wx] = self.stack.fixed_array(0);
                    self.sbx += sbx;
                    self.x += sbx;
                    self.wx = wx;
                    self.seen_width_command = true;
                    self.have_read_width = true;
                    self.reset_stack();
                }
            }
            Seac => self.handle_seac(SeacMode::Explicit, nesting_depth)?,
            // Sets the side bearing and the width (Type 1).
            Sbw => {
                if self.is_type1 {
                    let [x, y, wx, _wy] = self.stack.fixed_array(0);
                    self.x += x;
                    self.y += y;
                    self.sbx += x;
                    self.wx = wx;
                    self.seen_width_command = true;
                    self.have_read_width = true;
                    self.reset_stack();
                }
            }
            // Hints for hinters only.
            DotSection | Pop => {}
            HStem3 | VStem3 => self.reset_stack(),
            Div => self.stack.div(self.is_type1)?,
            CallOtherSubr => {
                let subr_index = self.stack.pop_i32()?;
                let num_args = self.stack.pop_i32()? as usize;
                let weights = self.context.weight_vector().len();
                match (subr_index, num_args) {
                    // The end of a flex: two curves from the collected vectors.
                    (0, 3) => {
                        self.is_flexing = false;
                        self.ensure_open();
                        self.handle_flex()?;
                    }
                    (1, 0) => self.is_flexing = true,
                    // Counter control hints.
                    (12 | 13, _) => self.reset_stack(),
                    (14..=18, _) if weights > 1 => self.handle_mm_blend(subr_index, num_args)?,
                    // Unknown: drop the arguments and go on.
                    _ => self.stack.drop(num_args),
                }
            }
            // Sets the current point without a move (Type 1).
            SetCurrentPoint => {
                if self.is_type1 {
                    let [x, y] = self.stack.fixed_array(0);
                    self.x = x;
                    self.y = y;
                    self.reset_stack();
                }
            }
        }
        Ok(true)
    }

    fn read_width(&mut self) {
        self.wx = self.stack.get_fixed(0);
        self.seen_width_command = true;
        self.have_read_width = true;
    }

    /// Starts a contour at the current point, closing an open one.
    fn move_to(&mut self) {
        if !self.is_open {
            self.is_open = true;
        } else {
            self.sink.close();
        }
        self.sink.move_to(self.x, self.y);
    }

    /// Draws an accented character from the base and accent charstrings.
    fn handle_seac(&mut self, mode: SeacMode, nesting_depth: u32) -> Result<(), Error> {
        if self.in_seac {
            return Err(Error::CharstringNestingDepthLimitExceeded);
        }
        self.in_seac = true;
        let accent_code = self.stack.pop_i32()?;
        let base_code = self.stack.pop_i32()?;
        let context = self.context;
        let [base_charstring, accent_charstring] =
            context.seac_components(base_code, accent_code)?;
        let dy = self.stack.pop_fixed();
        let dx = self.stack.pop_fixed();
        let sb = if self.is_type1 {
            // Type 1 has a side bearing operand.
            self.stack.pop_fixed()
        } else {
            if !self.stack.is_empty() && !self.seen_width_command {
                self.wx = self.stack.pop_fixed();
                self.seen_width_command = true;
            }
            Fixed::ZERO
        };
        // The metrics to restore afterwards.
        let mut sbx = self.sbx;
        let mut wx = self.wx;
        let seen_width = self.seen_width_command;
        let read_width = self.have_read_width;
        // FreeType places the base of an explicit seac at the origin.
        let (bx, by) = if mode == SeacMode::Explicit {
            (Fixed::ZERO, Fixed::ZERO)
        } else {
            (self.x, self.y)
        };
        // (charstring, x, y, whether its metrics apply if the glyph stated
        // none); the base's for an explicit seac.
        let base = (base_charstring, bx, by, mode == SeacMode::Explicit);
        let accent = (accent_charstring, dx + self.sbx - sb, dy, false);
        // FreeType draws the accent first for an implicit seac.
        let components = if mode == SeacMode::Implicit {
            [accent, base]
        } else {
            [base, accent]
        };
        for (charstring, x, y, maybe_use_metrics) in components {
            // Each component starts with fresh stems.
            self.reset_stack();
            self.seen_width_command = false;
            self.stem_count = 0;
            self.x = x;
            self.y = y;
            self.evaluate_impl(charstring, nesting_depth + 1)?;
            if maybe_use_metrics && !seen_width {
                sbx = self.sbx;
                wx = self.wx;
            }
        }
        self.seen_width_command = seen_width;
        self.have_read_width = read_width;
        self.sbx = sbx;
        self.wx = wx;
        self.in_seac = false;
        Ok(())
    }

    /// Emits the two curves of a Type 1 flex from the collected vectors, as
    /// fontTools does.
    fn handle_flex(&mut self) -> Result<(), Error> {
        let final_y = self.stack.pop_fixed();
        let final_x = self.stack.pop_fixed();
        // The flex height is unused.
        self.stack.pop_fixed();
        let p3y = self.stack.pop_fixed();
        let p3x = self.stack.pop_fixed();
        let bcp4y = self.stack.pop_fixed();
        let bcp4x = self.stack.pop_fixed();
        let bcp3y = self.stack.pop_fixed();
        let bcp3x = self.stack.pop_fixed();
        let p2y = self.stack.pop_fixed();
        let p2x = self.stack.pop_fixed();
        let bcp2y = self.stack.pop_fixed();
        let bcp2x = self.stack.pop_fixed();
        let bcp1y = self.stack.pop_fixed();
        let bcp1x = self.stack.pop_fixed();
        let rpy = self.stack.pop_fixed();
        let rpx = self.stack.pop_fixed();
        self.reset_stack();
        for value in [bcp1x + rpx, bcp1y + rpy, bcp2x, bcp2y, p2x, p2y] {
            self.stack.push(value)?;
        }
        self.emit_curves([PointMode::DxDy; 3])?;
        self.reset_stack();
        for value in [bcp3x, bcp3y, bcp4x, bcp4y, p3x, p3y] {
            self.stack.push(value)?;
        }
        self.emit_curves([PointMode::DxDy; 3])?;
        self.reset_stack();
        // The final position stays on the stack.
        self.stack.push(final_x)?;
        self.stack.push(final_y)?;
        Ok(())
    }

    /// Blends the points of a multiple master font with its weight vector,
    /// as FreeType does.
    fn handle_mm_blend(&mut self, subr_index: i32, num_args: usize) -> Result<(), Error> {
        let context = self.context;
        let weights = context.weight_vector();
        let num_points = (subr_index - 13) as usize + usize::from(subr_index == 18);
        if num_args != num_points * weights.len() {
            return Err(Error::InvalidBlendArguments);
        }
        // The points, then the deltas of each point for the weights after
        // the first, which FreeType ignores.
        let stack_base = self
            .stack
            .len()
            .checked_sub(num_args)
            .ok_or(Error::StackUnderflow)?;
        let mut delta_index = stack_base + num_points;
        for i in 0..num_points {
            let mut value = self.stack.get_fixed(stack_base + i);
            for &weight in weights.get(1..).unwrap_or_default() {
                value += self.stack.get_fixed(delta_index) * weight;
                delta_index += 1;
            }
            self.stack.set(stack_base + i, value)?;
        }
        self.stack.drop(num_args.saturating_sub(num_points));
        Ok(())
    }

    /// The operands left after `stack_ix`; 0 if it ran past the top.
    fn coords_remaining(&self) -> usize {
        self.stack.len().saturating_sub(self.stack_ix)
    }

    fn ensure_open(&mut self) {
        if !self.is_open {
            self.sink.move_to(Fixed::ZERO, Fixed::ZERO);
            self.is_open = true;
        }
    }

    fn emit_line(&mut self) {
        self.ensure_open();
        self.sink.line_to(self.x, self.y);
    }

    /// Emits curves: each three points from the stack as `modes` read them.
    fn emit_curves<const N: usize>(&mut self, modes: [PointMode; N]) -> Result<(), Error> {
        use PointMode::*;
        let initial_x = self.x;
        let initial_y = self.y;
        let mut count = 0;
        let mut points = [(Fixed::ZERO, Fixed::ZERO); 2];
        self.ensure_open();
        for mode in modes {
            let ix = self.stack_ix;
            let stack_used = match mode {
                DxDy => {
                    self.x += self.stack.get_fixed(ix);
                    self.y += self.stack.get_fixed(ix + 1);
                    2
                }
                XDy => {
                    self.y += self.stack.get_fixed(ix);
                    1
                }
                DxY => {
                    self.x += self.stack.get_fixed(ix);
                    1
                }
                DxInitialY => {
                    self.x += self.stack.get_fixed(ix);
                    self.y = initial_y;
                    1
                }
                // The delta applies to the coordinate that moved further;
                // the other returns to its start.
                DLargerCoordDist => {
                    let delta = self.stack.get_fixed(ix);
                    if (self.x - initial_x).abs() > (self.y - initial_y).abs() {
                        self.x += delta;
                        self.y = initial_y;
                    } else {
                        self.y += delta;
                        self.x = initial_x;
                    }
                    1
                }
                DxMaybeDy(do_dy) => {
                    self.x += self.stack.get_fixed(ix);
                    if do_dy {
                        self.y += self.stack.get_fixed(ix + 1);
                        2
                    } else {
                        1
                    }
                }
                MaybeDxDy(do_dx) => {
                    self.y += self.stack.get_fixed(ix);
                    if do_dx {
                        self.x += self.stack.get_fixed(ix + 1);
                        2
                    } else {
                        1
                    }
                }
            };
            self.stack_ix += stack_used;
            if count == 2 {
                let [(cx0, cy0), (cx1, cy1)] = points;
                self.sink.curve_to(cx0, cy0, cx1, cy1, self.x, self.y);
                count = 0;
            } else {
                if let Some(point) = points.get_mut(count) {
                    *point = (self.x, self.y);
                }
                count += 1;
            }
        }
        Ok(())
    }

    fn reset_stack(&mut self) {
        self.stack.clear();
        self.stack_ix = 0;
    }
}

/// 1/64 in 16.16.
const ONE_OVER_64: Fixed = Fixed::from_bits(0x400);

/// Applies a font matrix and a scale to the path, with FreeType's rounding.
pub(crate) struct TransformSink<'a, S> {
    inner: &'a mut S,
    matrix: Option<Matrix>,
    scale: Option<Fixed>,
}

impl<'a, S> TransformSink<'a, S> {
    pub(crate) fn new(inner: &'a mut S, transform: Transform) -> Self {
        Self {
            inner,
            matrix: (transform.matrix != Matrix::IDENTITY).then_some(transform.matrix),
            scale: transform.scale,
        }
    }

    fn transform(&self, x: Fixed, y: Fixed) -> (Fixed, Fixed) {
        // FreeType multiplies by 1/64 and drops the low 10 bits, which
        // gives font units, then applies the matrix.
        let x = Fixed::from_bits((x * ONE_OVER_64).to_bits() >> 10);
        let y = Fixed::from_bits((y * ONE_OVER_64).to_bits() >> 10);
        let (x, y) = match &self.matrix {
            Some(matrix) => matrix.transform(x, y),
            None => (x, y),
        };
        match self.scale {
            // Scaled to 26.6, then converted to 16.16.
            Some(scale) => (
                Fixed::from_bits((x * scale).to_bits() << 10),
                Fixed::from_bits((y * scale).to_bits() << 10),
            ),
            // Integer font units to 16.16.
            None => (
                Fixed::from_bits(x.to_bits() << 16),
                Fixed::from_bits(y.to_bits() << 16),
            ),
        }
    }
}

impl<S: CommandSink> CommandSink for TransformSink<'_, S> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        let (x, y) = self.transform(x, y);
        self.inner.move_to(x, y);
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        let (x, y) = self.transform(x, y);
        self.inner.line_to(x, y);
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        let (cx0, cy0) = self.transform(cx0, cy0);
        let (cx1, cy1) = self.transform(cx1, cy1);
        let (x, y) = self.transform(x, y);
        self.inner.curve_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.inner.close();
    }

    fn finish(&mut self) {
        self.inner.finish();
    }
}

#[derive(Copy, Clone)]
enum Pending {
    Move([Fixed; 2]),
    Line([Fixed; 2]),
    Curve([Fixed; 6]),
}

impl Pending {
    fn target(&self) -> [Fixed; 2] {
        match *self {
            Self::Move(point) | Self::Line(point) => point,
            Self::Curve([.., x, y]) => [x, y],
        }
    }
}

/// Drops empty contours and zero-length lines, as FreeType does.
pub(crate) struct NopFilterSink<'a, S> {
    is_open: bool,
    start: Option<[Fixed; 2]>,
    pending: Option<Pending>,
    inner: &'a mut S,
}

impl<'a, S: CommandSink> NopFilterSink<'a, S> {
    pub(crate) fn new(inner: &'a mut S) -> Self {
        Self {
            is_open: false,
            start: None,
            pending: None,
            inner,
        }
    }

    fn flush_pending(&mut self, for_close: bool) {
        match self.pending.take() {
            Some(Pending::Move([x, y])) => {
                if !for_close {
                    self.is_open = true;
                    self.inner.move_to(x, y);
                    self.start = Some([x, y]);
                }
            }
            Some(Pending::Line([x, y])) => {
                if !for_close || self.start != Some([x, y]) {
                    self.inner.line_to(x, y);
                }
            }
            Some(Pending::Curve([cx0, cy0, cx1, cy1, x, y])) => {
                self.inner.curve_to(cx0, cy0, cx1, cy1, x, y);
            }
            None => {}
        }
    }
}

impl<S: CommandSink> CommandSink for NopFilterSink<'_, S> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.pending = Some(Pending::Move([x, y]));
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        // A line to the current point is dropped.
        if self
            .pending
            .is_some_and(|pending| pending.target() == [x, y])
        {
            return;
        }
        self.flush_pending(false);
        self.pending = Some(Pending::Line([x, y]));
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        self.flush_pending(false);
        self.pending = Some(Pending::Curve([cx0, cy0, cx1, cy1, x, y]));
    }

    fn close(&mut self) {
        self.flush_pending(true);
        if self.is_open {
            self.inner.close();
            self.is_open = false;
        }
    }

    fn finish(&mut self) {
        self.close();
        self.inner.finish();
    }
}

/// Sends the path to a pen.
struct PenSink<'a, P: ?Sized>(&'a mut P);

impl<P: OutlinePen + ?Sized> CommandSink for PenSink<'_, P> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.0.move_to(x.to_f32(), y.to_f32());
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        self.0.line_to(x.to_f32(), y.to_f32());
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        self.0.curve_to(
            cx0.to_f32(),
            cy0.to_f32(),
            cx1.to_f32(),
            cy1.to_f32(),
            x.to_f32(),
            y.to_f32(),
        );
    }

    fn close(&mut self) {
        self.0.close();
    }
}
