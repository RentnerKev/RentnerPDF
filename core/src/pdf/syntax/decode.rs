//! Meter the expansion of each PDF stream filter before downstream parsing or rendering.
//! Predictor rows have an independent fixed cap. Chained filters and compressed
//! object indexes consume the same bytes as the page importer and native redraw.

use std::borrow::Cow;

use super::filters::stage as replay;
use crate::deflate::{InflateError, inflate_pdf};

use super::meter::{Exceeded, Meter};

/// Longest predictor row accepted (bytes), with any limits.
pub const MAX_PREDICTOR_ROW: usize = 64 * 1024 * 1024;

/// Pieces a stage hands to the next one.
const CHUNK: usize = 32 * 1024;

/// Hard limit on the number of filters applied to a decoded stream.
const MAX_STAGES: usize = 32;

/// A stream filter the interpreter knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Hexadecimal ASCII data.
    AsciiHex,
    /// Base-85 ASCII data.
    Ascii85,
    /// LZW-compressed data.
    Lzw,
    /// DEFLATE-compressed data.
    Flate,
    /// PDF run-length encoded data.
    RunLength,
    /// A crypt filter handled by the import encryption policy.
    Crypt,
    /// `DCTDecode`, `JPXDecode`, `JBIG2Decode`, `CCITTFaxDecode`: the interpreter
    /// does not decode streams with them where the budget applies.
    Image,
}

impl Filter {
    /// The filter a name selects, with the abbreviations the interpreter reads.
    pub(super) fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"ASCIIHexDecode" | b"AHx" => Self::AsciiHex,
            b"ASCII85Decode" | b"A85" => Self::Ascii85,
            b"LZWDecode" | b"LZW" => Self::Lzw,
            b"FlateDecode" | b"Fl" => Self::Flate,
            b"RunLengthDecode" | b"RL" => Self::RunLength,
            b"CCITTFaxDecode" | b"CCF" | b"JBIG2Decode" | b"DCTDecode" | b"DCT" | b"JPXDecode" => {
                Self::Image
            }
            b"Crypt" => Self::Crypt,
            _ => return None,
        })
    }

    /// The most bytes one input byte can become.
    fn ratio(self) -> u64 {
        match self {
            Self::AsciiHex | Self::Image => 1,
            Self::Crypt => 2,
            Self::Ascii85 => 4,
            Self::RunLength => 128,
            Self::Flate => 1032,
            Self::Lzw => 4096,
        }
    }
}

/// `/DecodeParms` of a Flate or LZW filter, typed like the interpreter reads
/// them: values that do not fit fall back to the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    /// Predictor algorithm from the stream's decode parameters.
    pub predictor: u8,
    /// Number of color components in each sample.
    pub colors: u8,
    /// Bits per component.
    pub bits: u8,
    /// Number of samples per predictor row.
    pub columns: usize,
    /// Whether LZW increases the code width one entry early.
    pub early_change: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            predictor: 1,
            colors: 1,
            bits: 8,
            columns: 1,
            early_change: true,
        }
    }
}

impl Params {
    /// The row a predictor allocates, in bytes; `None` where the interpreter's
    /// arithmetic overflows or the row is beyond [`MAX_PREDICTOR_ROW`].
    pub(super) fn predictor_row(self) -> Option<usize> {
        if self.predictor == 1 {
            return Some(0);
        }
        let bits_per_pixel = u8::try_from(u16::from(self.bits) * u16::from(self.colors)).ok()?;
        let row = self
            .columns
            .checked_mul(usize::from(bits_per_pixel))?
            .div_ceil(8);
        ((1..=MAX_PREDICTOR_ROW).contains(&row)).then_some(row)
    }
}

/// Why a stream cannot be decoded within the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The budget is used up.
    Budget,
    /// Predictor parameters beyond [`MAX_PREDICTOR_ROW`] (a fixed bound).
    Predictor,
    /// Input the budget cannot safely bound or beyond a fixed structural guard.
    Structure(&'static str),
    /// A stream embedded as a direct PDF value.
    DirectStream,
    /// Encrypted letterheads are unsupported.
    Encrypted,
}

impl From<Exceeded> for Refusal {
    fn from(_: Exceeded) -> Self {
        Self::Budget
    }
}

/// Whether the interpreter hands the data out as it is: no filters, or only
/// decryption.
pub(super) fn is_copy(chain: &[(Filter, Params)]) -> bool {
    match chain.split_first() {
        None => true,
        Some(((Filter::Crypt, _), rest)) => rest.is_empty(),
        Some(_) => false,
    }
}

/// Measures each filter's work and optionally retains the exact decoded data.
///
/// # Errors
///
/// [`Refusal::Budget`] when the meter runs out, [`Refusal::Predictor`] for
/// predictor rows beyond the fixed bound.
pub(super) fn measure(
    raw: &[u8],
    chain: &[(Filter, Params)],
    meter: &mut Meter,
    collect: Option<&mut Vec<u8>>,
) -> Result<(), Refusal> {
    if chain.len() > MAX_STAGES {
        return Err(Refusal::Structure("more than 32 filters on a stream"));
    }
    if chain.iter().any(|(filter, _)| *filter == Filter::Image) {
        return Ok(());
    }
    let chain = match chain.split_first() {
        Some(((Filter::Crypt, _), rest)) => rest,
        _ => chain,
    };
    let mut input = Cow::Borrowed(raw);
    for (index, &(filter, params)) in chain.iter().enumerate() {
        if filter == Filter::Crypt {
            return Ok(());
        }
        let predictor = matches!(filter, Filter::Flate | Filter::Lzw);
        if predictor {
            let row = params.predictor_row().ok_or(Refusal::Predictor)?;
            meter.charge_bytes(row, 1)?;
        }
        meter.charge_bytes(input.len(), 1)?;
        let materialize = collect.is_some() || index + 1 < chain.len();
        if materialize
            && filter == Filter::AsciiHex
            && let Some(decoded) = packed_hex(&input, meter.left())
        {
            // Keep the original measured output and replay-input charges.
            meter.charge_bytes(decoded.len(), 1)?;
            meter.charge_bytes(input.len(), 1)?;
            input = Cow::Owned(decoded);
            continue;
        }
        let before = meter.used();
        let measured = if materialize && filter == Filter::Flate && params.predictor == 1 {
            let mut output = Vec::new();
            measure_flate(&input, |bytes| {
                meter.charge_bytes(bytes.len(), 1)?;
                output.extend_from_slice(bytes);
                Ok(())
            })
            .map(|()| Some(output))
        } else {
            measure_filter(&input, filter, params, &mut |bytes| {
                Ok(meter.charge_bytes(bytes, 1)?)
            })
            .map(|()| None)
        };
        match measured {
            Ok(Some(decoded)) => {
                meter.charge_bytes(input.len(), 1)?;
                input = Cow::Owned(decoded);
                continue;
            }
            Ok(None) => {}
            Err(Stop::Exceeded) => return Err(Refusal::Budget),
            // Keep the conservative charge when the exact expansion is unavailable.
            Err(Stop::Irregular) => meter.charge_bytes(input.len(), filter.ratio())?,
        }
        let expanded = meter.used() - before;
        if predictor && params.predictor != 1 {
            meter.charge(expanded)?;
        }
        if materialize {
            // Use the same filter implementation as the parser on an isolated
            // stream, after checking input, output and predictor allocations.
            meter.charge_bytes(input.len(), 1)?;
            let Some(output) = replay(&input, filter, params) else {
                return Ok(());
            };
            if u64::try_from(output.len()).unwrap_or(u64::MAX) > expanded {
                return Err(Refusal::Structure("unexpected stream expansion"));
            }
            input = Cow::Owned(output);
        }
    }
    if let Some(output) = collect {
        *output = input.into_owned();
    }
    Ok(())
}

/// Packed pairs are the same in the native and WASM ASCIIHex decoders.
/// Anything else, including a tight budget, uses the measured replay path.
fn packed_hex(raw: &[u8], remaining: u64) -> Option<Vec<u8>> {
    let digits = raw.strip_suffix(b">").unwrap_or(raw);
    let (pairs, trailing) = digits.as_chunks::<2>();
    let work = raw.len().checked_add(pairs.len())?;
    if !trailing.is_empty() || u64::try_from(work).ok()? > remaining {
        return None;
    }
    let mut decoded = Vec::with_capacity(pairs.len());
    for &[high, low] in pairs {
        let high = char::from(high).to_digit(16)?;
        let low = char::from(low).to_digit(16)?;
        decoded.push(((high << 4) | low) as u8);
    }
    Some(decoded)
}

fn measure_flate(input: &[u8], emit: impl FnMut(&[u8]) -> Result<(), Stop>) -> Result<(), Stop> {
    inflate_pdf(input, emit)
        .map(|_| ())
        .map_err(|error| match error {
            InflateError::Invalid => Stop::Irregular,
            InflateError::Output(stop) => stop,
        })
}

fn measure_filter(
    input: &[u8],
    filter: Filter,
    params: Params,
    emit: &mut Emit<'_>,
) -> Result<(), Stop> {
    let mut stage: Box<dyn Stage> = match filter {
        Filter::AsciiHex => Box::new(AsciiHex::default()),
        Filter::Ascii85 => Box::new(Ascii85::default()),
        Filter::RunLength => Box::new(RunLength::default()),
        Filter::Lzw => Box::new(Lzw::new(params.early_change)),
        Filter::Flate => return measure_flate(input, |bytes| emit(bytes.len())),
        // Excluded by `measure`.
        Filter::Crypt | Filter::Image => return Ok(()),
    };
    input
        .chunks(CHUNK)
        .try_for_each(|piece| stage.push(piece, emit))?;
    stage.finish(emit)
}

/// Why a pipeline stopped early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Exceeded,
    /// The data is malformed in a way the interpreter may read differently.
    Irregular,
}

impl From<Exceeded> for Stop {
    fn from(_: Exceeded) -> Self {
        Self::Exceeded
    }
}

type Emit<'e> = dyn FnMut(usize) -> Result<(), Stop> + 'e;

/// One filter of a pipeline.
trait Stage {
    /// Decodes the next piece of input and passes decoded byte counts to `emit`.
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop>;
    /// The input has ended.
    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop>;
}

/// Batches charges at the boundaries of the measured output chunks.
#[derive(Default)]
struct Out {
    bytes: usize,
}

impl Out {
    fn extend(&mut self, bytes: usize, emit: &mut Emit<'_>) -> Result<(), Stop> {
        self.bytes += bytes;
        if self.bytes >= CHUNK {
            self.flush(emit)?;
        }
        Ok(())
    }

    /// Counts a repeated-byte run of at most 128 bytes, splitting at the
    /// chunk boundary as if each byte were emitted individually.
    fn repeat(&mut self, bytes: usize, emit: &mut Emit<'_>) -> Result<(), Stop> {
        let until_flush = CHUNK - self.bytes;
        if bytes < until_flush {
            self.bytes += bytes;
        } else {
            emit(CHUNK)?;
            self.bytes = bytes - until_flush;
        }
        Ok(())
    }

    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if self.bytes != 0 {
            emit(std::mem::take(&mut self.bytes))?;
        }
        Ok(())
    }
}

/// `ASCIIHexDecode`: hex digit pairs up to `>`, white space skipped; other
/// characters fail.
#[derive(Default)]
struct AsciiHex {
    pending: bool,
    done: bool,
}

impl Stage for AsciiHex {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::default();
        for &byte in input {
            if self.done {
                break;
            }
            if byte == b'>' {
                self.done = true;
                if self.pending {
                    out.extend(1, emit)?;
                }
            } else if byte.is_ascii_hexdigit() {
                if self.pending {
                    out.extend(1, emit)?;
                }
                self.pending = !self.pending;
            } else if !super::lexer::is_white(byte) {
                self.done = true;
            }
        }
        out.flush(emit)
    }

    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if !self.done && std::mem::take(&mut self.pending) {
            emit(1)?;
        }
        Ok(())
    }
}

/// `ASCII85Decode`: groups of five characters, `z` for four zeros, `~` ends;
/// other characters fail.
#[derive(Default)]
struct Ascii85 {
    value: u64,
    length: usize,
    done: bool,
}

impl Ascii85 {
    /// Decodes a complete or final group; `false` where the interpreter fails.
    fn flush(&mut self, out: &mut Out, emit: &mut Emit<'_>) -> Result<bool, Stop> {
        let length = self.length;
        if length == 0 {
            return Ok(true);
        }
        if length == 1 {
            return Ok(false);
        }
        let mut value = std::mem::take(&mut self.value);
        self.length = 0;
        for _ in length..5 {
            value = value * 85 + 84;
        }
        if u32::try_from(value).is_err() {
            return Ok(false);
        }
        out.extend(length - 1, emit)?;
        Ok(true)
    }
}

impl Stage for Ascii85 {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::default();
        for &byte in input {
            if self.done {
                break;
            }
            match byte {
                _ if super::lexer::is_white(byte) => {}
                b'!'..=b'u' => {
                    self.value = self.value * 85 + u64::from(byte - b'!');
                    self.length += 1;
                    if self.length == 5 && !self.flush(&mut out, emit)? {
                        self.done = true;
                    }
                }
                b'z' => {
                    if self.flush(&mut out, emit)? {
                        out.extend(4, emit)?;
                    } else {
                        self.done = true;
                    }
                }
                b'~' => {
                    self.flush(&mut out, emit)?;
                    self.done = true;
                }
                _ => self.done = true,
            }
        }
        out.flush(emit)
    }

    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if !self.done {
            let mut out = Out::default();
            self.flush(&mut out, emit)?;
            out.flush(emit)?;
            self.done = true;
        }
        Ok(())
    }
}

/// `RunLengthDecode`: literal runs and repeated bytes up to 128.
#[derive(Default)]
struct RunLength {
    state: Run,
}

#[derive(Default, Clone, Copy)]
enum Run {
    #[default]
    Length,
    Literal(usize),
    Repeat(usize),
    Done,
}

impl Stage for RunLength {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::default();
        let mut rest = input;
        while let Some((&byte, tail)) = rest.split_first() {
            match self.state {
                Run::Done => break,
                Run::Length => {
                    rest = tail;
                    self.state = match byte {
                        128 => Run::Done,
                        0..=127 => Run::Literal(usize::from(byte) + 1),
                        _ => Run::Repeat(257 - usize::from(byte)),
                    };
                }
                Run::Literal(count) => {
                    let taken = count.min(rest.len());
                    out.extend(taken, emit)?;
                    rest = rest.get(taken..).unwrap_or_default();
                    self.state = if taken == count {
                        Run::Length
                    } else {
                        Run::Literal(count - taken)
                    };
                }
                Run::Repeat(count) => {
                    rest = tail;
                    out.repeat(count, emit)?;
                    self.state = Run::Length;
                }
            }
        }
        out.flush(emit)
    }

    fn finish(&mut self, _: &mut Emit<'_>) -> Result<(), Stop> {
        Ok(())
    }
}

/// `LZWDecode` with the interpreter's table: codes of 9 to 12 bits, at most
/// 4,096 entries, `EarlyChange`; invalid codes fail.
struct Lzw {
    early_change: bool,
    /// Entries from 258 on: prefix code, last byte, length.
    entries: Vec<(u16, u8, u16)>,
    previous: Option<u16>,
    bits: u64,
    bit_count: u32,
    done: bool,
    scratch: Vec<u8>,
    output: Option<Vec<u8>>,
}

pub(super) fn lzw_bytes(input: &[u8], early_change: bool) -> Option<Vec<u8>> {
    let mut reader = Lzw::new(early_change);
    reader.output = Some(Vec::new());
    reader.push(input, &mut |_| Ok(())).ok()?;
    reader.output
}

const LZW_CLEAR: u16 = 256;
const LZW_END: u16 = 257;
const LZW_FIRST: usize = 258;
const LZW_MAX: usize = 4096;

impl Lzw {
    fn new(early_change: bool) -> Self {
        Self {
            early_change,
            entries: Vec::new(),
            previous: None,
            bits: 0,
            bit_count: 0,
            done: false,
            scratch: Vec::new(),
            output: None,
        }
    }

    fn size(&self) -> usize {
        LZW_FIRST + self.entries.len()
    }

    fn code_length(&self) -> u32 {
        let adjusted = self.size() + usize::from(self.early_change);
        if adjusted >= 2048 {
            12
        } else if adjusted >= 1024 {
            11
        } else if adjusted >= 512 {
            10
        } else {
            9
        }
    }

    /// The bytes of `code` into `scratch`; `false` for codes without bytes.
    fn expand(&mut self, code: u16) -> bool {
        self.scratch.clear();
        let mut current = code;
        loop {
            if current < 256 {
                self.scratch.push(u8::try_from(current).unwrap_or_default());
                break;
            }
            let Some(&(prefix, byte, _)) = self.entries.get(usize::from(current) - LZW_FIRST)
            else {
                return false;
            };
            self.scratch.push(byte);
            current = prefix;
        }
        self.scratch.reverse();
        true
    }

    fn length(&self, code: u16) -> u16 {
        if code < 256 {
            1
        } else {
            self.entries
                .get(usize::from(code).wrapping_sub(LZW_FIRST))
                .map_or(0, |entry| entry.2)
        }
    }

    fn register(&mut self, previous: u16, byte: u8) -> bool {
        if self.size() >= LZW_MAX {
            return false;
        }
        let length = self.length(previous).saturating_add(1);
        self.entries.push((previous, byte, length));
        true
    }

    /// Handles one code; `false` where the interpreter stops.
    fn code(&mut self, code: u16, out: &mut Out, emit: &mut Emit<'_>) -> Result<bool, Stop> {
        match code {
            LZW_CLEAR => {
                self.entries.clear();
                self.previous = None;
            }
            LZW_END => return Ok(false),
            _ => {
                let size = self.size();
                if usize::from(code) < size {
                    if !self.expand(code) {
                        return Ok(false);
                    }
                    let first = self.scratch.first().copied().unwrap_or_default();
                    out.extend(self.scratch.len(), emit)?;
                    if let Some(previous) = self.previous {
                        self.register(previous, first);
                    }
                } else if usize::from(code) == size
                    && let Some(previous) = self.previous
                {
                    if !self.expand(previous) {
                        return Ok(false);
                    }
                    let first = self.scratch.first().copied().unwrap_or_default();
                    if !self.register(previous, first) || !self.expand(code) {
                        return Ok(false);
                    }
                    out.extend(self.scratch.len(), emit)?;
                } else {
                    return Ok(false);
                }
                if let Some(output) = &mut self.output {
                    output
                        .try_reserve(self.scratch.len())
                        .map_err(|_| Stop::Exceeded)?;
                    output.extend_from_slice(&self.scratch);
                }
                self.previous = Some(code);
            }
        }
        Ok(true)
    }
}

impl Stage for Lzw {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::default();
        for &byte in input {
            if self.done {
                break;
            }
            self.bits = (self.bits << 8) | u64::from(byte);
            self.bit_count += 8;
            loop {
                let length = self.code_length();
                if self.bit_count < length {
                    break;
                }
                let shift = self.bit_count - length;
                let code =
                    u16::try_from((self.bits >> shift) & ((1 << length) - 1)).unwrap_or(LZW_END);
                self.bit_count = shift;
                self.bits &= (1 << shift) - 1;
                if !self.code(code, &mut out, emit)? {
                    if code != LZW_END {
                        self.output = None;
                    }
                    self.done = true;
                    break;
                }
            }
        }
        out.flush(emit)
    }

    fn finish(&mut self, _: &mut Emit<'_>) -> Result<(), Stop> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, Meter, Params, Refusal, measure, measure_flate, packed_hex, replay};

    #[test]
    fn packed_hex_matches_replay_and_keeps_its_work_charge() {
        for raw in [b"FE007ac1".as_slice(), b"626F6F6B>", b"", b">"] {
            let params = Params::default();
            let expected = replay(raw, Filter::AsciiHex, params);
            assert_eq!(packed_hex(raw, u64::MAX), expected);
            let work = (2 * raw.len() + expected.as_ref().map_or(0, Vec::len)) as u64;
            let mut meter = Meter::new(work);
            let mut decoded = Vec::new();
            assert!(
                measure(
                    raw,
                    &[(Filter::AsciiHex, params)],
                    &mut meter,
                    Some(&mut decoded)
                )
                .is_ok()
            );
            assert_eq!(Some(decoded), expected);
            assert_eq!(meter.used(), work);
        }
        // Unpacked, odd and terminated inputs keep the interpreter's decoding behavior.
        for raw in [b"00 7a".as_slice(), b"7", b"00>FF"] {
            assert!(packed_hex(raw, u64::MAX).is_none());
        }
    }

    #[test]
    fn irregular_flate_keeps_the_conservative_fallback_charge() {
        // A zlib stream containing "abc" with a mismatched Adler-32.
        let input = b"\x78\x01\x01\x03\x00\xfc\xffabc\x02\x4d\x01\x26";
        let chain = [(Filter::Flate, Params::default())];
        let expected = input.len() as u64 * (1 + Filter::Flate.ratio()) + 3;
        let mut meter = Meter::new(expected);
        assert_eq!(measure(input, &chain, &mut meter, None), Ok(()));
        assert_eq!(meter.used(), expected);
        assert_eq!(
            measure(input, &chain, &mut Meter::new(expected - 1), None),
            Err(Refusal::Budget),
        );
        let expected = expected + input.len() as u64;
        let mut output = Vec::new();
        let mut meter = Meter::new(expected);
        assert_eq!(
            measure(input, &chain, &mut meter, Some(&mut output)),
            Ok(())
        );
        assert_eq!(meter.used(), expected);
        assert_eq!(
            Some(output),
            replay(input, Filter::Flate, Params::default())
        );
    }

    #[test]
    fn materialized_flate_preserves_bytes_and_replay_work_charge() {
        let params = Params::default();
        let chain = [(Filter::Flate, params)];
        for raw in [
            b"\x01\x03\x00\xfc\xffabc".as_slice(),
            b"\x78\x01\x01\x03\x00\xfc\xffabc\x02\x4d\x01\x27",
        ] {
            let work = (raw.len() * 2 + 3) as u64;
            let mut meter = Meter::new(work);
            let mut output = Vec::new();
            assert_eq!(measure(raw, &chain, &mut meter, Some(&mut output)), Ok(()));
            assert_eq!(Some(output), replay(raw, Filter::Flate, params));
            assert_eq!(meter.used(), work);
            assert_eq!(
                measure(
                    raw,
                    &chain,
                    &mut Meter::new(work - 1),
                    Some(&mut Vec::new())
                ),
                Err(Refusal::Budget),
            );
        }
    }

    #[test]
    fn materialized_multiblock_flate_matches_the_pdf_filter() {
        let stored_then_fixed = b"\x00\x01\x00\xfe\xffA\x8b\x00\x00";
        // A 15-bit maximum with a one-bit end symbol exercises the alignment
        // between a dynamic block and a following fixed or stored block.
        let dynamic_then_fixed = b"\x04\xe0\x81\x92\x24\x49\x92\x24\xc9\x12\x8b\x9a\x47\x56\xcf\xde\x7b\xff\xff\xb9\x08\x65\x11\x00";
        let dynamic_then_stored = b"\x04\xe0\x81\x92\x24\x49\x92\x24\xc9\x12\x8b\x9a\x47\x56\xcf\xde\x7b\xff\xff\xb9\x08\x25\x03\x00\xfc\xffabc";
        let zlib = [
            b"\x78\x01".as_slice(),
            dynamic_then_fixed,
            b"\x00\x5b\x00\x59",
        ]
        .concat();
        let params = Params::default();
        let chain = [(Filter::Flate, params)];
        for (raw, bytes) in [
            (stored_then_fixed.as_slice(), b"AX".as_slice()),
            (dynamic_then_fixed, b"\0\0X"),
            (dynamic_then_stored, b"\0\0abc"),
            (zlib.as_slice(), b"\0\0X"),
        ] {
            let mut decoded = Vec::new();
            let result = measure_flate(raw, |chunk| {
                decoded.extend_from_slice(chunk);
                Ok(())
            });
            assert_eq!(result, Ok(()));
            assert_eq!(decoded, bytes);

            let work = (raw.len() * 2 + bytes.len()) as u64;
            let mut output = Vec::new();
            let mut meter = Meter::new(work);
            assert_eq!(measure(raw, &chain, &mut meter, Some(&mut output)), Ok(()));
            assert_eq!(Some(output), replay(raw, Filter::Flate, params));
            assert_eq!(meter.used(), work);
            assert_eq!(
                measure(
                    raw,
                    &chain,
                    &mut Meter::new(work - 1),
                    Some(&mut Vec::new())
                ),
                Err(Refusal::Budget),
            );
        }
    }

    /// Data for every filter: valid streams, and some with a byte changed, added or missing.
    fn samples(filter: Filter) -> Vec<Vec<u8>> {
        let long = b"J,g]g3$]7KIKEO".repeat(4000);
        let valid: Vec<Vec<u8>> = match filter {
            Filter::AsciiHex => vec![b"48 65 6C\n6c 6F 7>".to_vec(), b"4865 6".repeat(9000)],
            Filter::Ascii85 => vec![b"87cURD]i,\"Ebo80~>".to_vec(), b"zz 5l z~>".to_vec(), long],
            Filter::RunLength => vec![
                [&[2, 1, 2, 3, 254, 9, 0, 7, 129, 5][..], &[128]].concat(),
                [129, 3].repeat(700),
                [&[127][..], &[42; 128]].concat().repeat(300),
            ],
            // The example of the PDF specification, and codes of nine bits that only repeat.
            Filter::Lzw => vec![
                vec![0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01],
                [&[0x80, 0x0B, 0x60][..], &[0x50; 6000]].concat(),
            ],
            Filter::Flate => vec![b"\x01\x03\x00\xfc\xffabc".to_vec()],
            Filter::Crypt | Filter::Image => Vec::new(),
        };
        let mut all = valid.clone();
        for data in valid {
            let middle = data.len() / 2;
            for byte in [0, b'~', b'x', 0xFF, 128] {
                let mut changed = data.clone();
                changed[middle] = byte;
                all.push(changed.clone());
                changed.insert(middle, byte);
                all.push(changed);
            }
            all.push(data[..middle].to_vec());
            all.push(data[..data.len() - 1].to_vec());
        }
        all.push(Vec::new());
        all
    }

    const FILTERS: [(&str, Filter); 5] = [
        ("ASCIIHexDecode", Filter::AsciiHex),
        ("ASCII85Decode", Filter::Ascii85),
        ("RunLengthDecode", Filter::RunLength),
        ("LZWDecode", Filter::Lzw),
        ("FlateDecode", Filter::Flate),
    ];

    // The budget protects everything after it only if no filter writes more than was counted.
    #[test]
    fn filters_never_write_more_than_the_meter_counted() {
        for (name, filter) in FILTERS {
            assert_eq!(Filter::from_name(name.as_bytes()), Some(filter));
            for data in samples(filter) {
                for early_change in [true, false] {
                    let params = Params {
                        early_change,
                        ..Params::default()
                    };
                    let chain = [(filter, params)];
                    let mut counted = Meter::new(u64::MAX);
                    assert_eq!(measure(&data, &chain, &mut counted, None), Ok(()));
                    let read = data.len() as u64;
                    let decoded = replay(&data, filter, params);
                    let written = decoded.as_ref().map_or(0, Vec::len) as u64;
                    assert!(counted.used() >= read + written, "{name}: {data:02X?}");

                    let mut output = b"unchanged".to_vec();
                    let mut meter = Meter::new(u64::MAX);
                    assert_eq!(
                        measure(&data, &chain, &mut meter, Some(&mut output)),
                        Ok(())
                    );
                    let expected = decoded.unwrap_or_else(|| b"unchanged".to_vec());
                    assert_eq!(output, expected, "{name}");
                    // A budget below the work is refused.
                    if meter.used() > 0 {
                        let mut small = Meter::new(meter.used() - 1);
                        let result = measure(&data, &chain, &mut small, Some(&mut output));
                        assert_eq!(result, Err(Refusal::Budget), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn chained_filters_are_decoded_one_after_another() {
        let params = Params::default();
        // "Hello" in base 85, written as hexadecimal digits.
        let hex: Vec<u8> = b"87cURDZ~>"
            .iter()
            .flat_map(|byte| format!("{byte:02x}").into_bytes())
            .collect();
        let chain = [(Filter::AsciiHex, params), (Filter::Ascii85, params)];
        for crypt in [false, true] {
            let mut chain = chain.to_vec();
            if crypt {
                // Data is decrypted before this point.
                chain.insert(0, (Filter::Crypt, params));
            }
            let mut output = Vec::new();
            let mut meter = Meter::new(u64::MAX);
            assert_eq!(measure(&hex, &chain, &mut meter, Some(&mut output)), Ok(()));
            assert_eq!(output, b"Hello");
        }
        // Image filters and later crypt filters leave the data to others.
        for other in [Filter::Image, Filter::Crypt] {
            let mut output = Vec::new();
            let chain = [chain[0], (other, params)];
            let mut meter = Meter::new(u64::MAX);
            assert_eq!(measure(&hex, &chain, &mut meter, Some(&mut output)), Ok(()));
            assert!(output.is_empty());
        }
        let long = [chain[0]; 33];
        let refusal = measure(&hex, &long, &mut Meter::new(u64::MAX), None);
        assert!(matches!(refusal, Err(Refusal::Structure(_))), "{refusal:?}");
        assert_eq!(Filter::from_name(b"Unknown"), None);
    }

    #[test]
    fn predictors_are_counted_and_limited() {
        // Two rows of three bytes, each one "up" from the row above.
        let rows = b"\x01\x08\x00\xf7\xff\x02\x01\x02\x03\x02\x01\x01\x01";
        let params = Params {
            predictor: 12,
            columns: 3,
            ..Params::default()
        };
        let mut output = Vec::new();
        let mut meter = Meter::new(u64::MAX);
        let chain = [(Filter::Flate, params)];
        assert_eq!(measure(rows, &chain, &mut meter, Some(&mut output)), Ok(()));
        assert_eq!(output, [1, 2, 3, 2, 3, 4]);
        for params in [
            Params {
                columns: 0,
                ..params
            },
            Params {
                columns: usize::MAX,
                ..params
            },
            Params {
                columns: super::MAX_PREDICTOR_ROW + 1,
                ..params
            },
            Params {
                colors: 32,
                bits: 16,
                ..params
            },
        ] {
            let chain = [(Filter::Lzw, params)];
            let result = measure(rows, &chain, &mut Meter::new(u64::MAX), None);
            assert_eq!(result, Err(Refusal::Predictor), "{params:?}");
        }
    }
}
