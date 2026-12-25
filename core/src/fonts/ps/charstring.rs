//! The evaluation of Type 1 and Type 2 (CFF) charstrings into outlines, as
//! read-fonts evaluates them after FreeType's `psintrp.c`.

mod evaluator;
mod sinks;

use evaluator::Evaluator;
use sinks::PenSink;
pub(crate) use sinks::{NopFilterSink, TransformSink};

use super::Error;
use super::blend::BlendState;
use super::fixed::Fixed;
use super::transform::Transform;
use crate::fonts::pen::OutlinePen;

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
