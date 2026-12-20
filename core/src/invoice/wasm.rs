//! The ABI of the invoice WebAssembly module: one reading or validation at
//! a time per instance. The host writes only the returned input range and
//! reads only the output range. The next input request invalidates the
//! input range; the next reading, validation or a release invalidates the
//! output range.

use std::cell::RefCell;

use super::{Limits, Source, read, validate};

/// Raised when the exports or their meaning change.
const ABI_VERSION: u32 = 2;

#[derive(Default)]
struct Runtime {
    input: Option<Vec<u8>>,
    output: Vec<u8>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[repr(u32)]
enum Status {
    Ok = 0,
    NoInput = 1,
    InvalidText = 2,
}

/// A limit from JavaScript: a number of at least 0, or Infinity.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the conversion saturates, and Infinity lifts the limit"
)]
fn limit(value: f64) -> usize {
    value as usize
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_abi_version() -> u32 {
    ABI_VERSION
}

/// Allocates `len` bytes for the XML. Returns their address, 1 for none, or
/// 0 when the memory is not available.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_input(len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.input = None;
        let len = len as usize;
        let mut input = Vec::new();
        if input.try_reserve_exact(len).is_err() {
            return 0;
        }
        if len == 0 {
            runtime.input = Some(input);
            return 1;
        }
        input.resize(len, 0);
        let pointer = input.as_mut_ptr() as u32;
        runtime.input = Some(input);
        pointer
    })
}

/// Runs `json` on the input, the UTF-8 of a string if `text` is not 0, and
/// keeps its JSON as the output.
fn run(
    text: u32,
    [input_bytes, depth, elements, attributes]: [f64; 4],
    json: fn(Source<'_>, &Limits) -> String,
) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.output = Vec::new();
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        let source = if text == 0 {
            Source::Bytes(&input)
        } else {
            match std::str::from_utf8(&input) {
                Ok(text) => Source::Text(text),
                Err(_) => return Status::InvalidText as u32,
            }
        };
        let limits = Limits {
            input_bytes: limit(input_bytes),
            depth: limit(depth),
            elements: limit(elements),
            attributes: limit(attributes),
        };
        runtime.output = json(source, &limits).into_bytes();
        Status::Ok as u32
    })
}

/// Reads the input, the UTF-8 of a string if `text` is not 0, and keeps
/// the JSON of the reading as the output.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_read(
    text: u32,
    input_bytes: f64,
    depth: f64,
    elements: f64,
    attributes: f64,
) -> u32 {
    run(
        text,
        [input_bytes, depth, elements, attributes],
        |source, limits| read(source, limits).to_json(),
    )
}

/// Validates the input, the UTF-8 of a string if `text` is not 0, and
/// keeps the JSON of the validation as the output.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_validate(
    text: u32,
    input_bytes: f64,
    depth: f64,
    elements: f64,
    attributes: f64,
) -> u32 {
    run(
        text,
        [input_bytes, depth, elements, attributes],
        |source, limits| validate(source, limits).to_json(),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_output_ptr() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.output.as_ptr() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_output_len() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.output.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_invoice_release() {
    RUNTIME.with_borrow_mut(|runtime| *runtime = Runtime::default());
}
