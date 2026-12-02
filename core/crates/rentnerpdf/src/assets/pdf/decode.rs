//! Stream filters as hayro-syntax 0.9 applies them, measured without
//! keeping their output.
//!
//! hayro-syntax decodes a stream completely and without a size limit, one
//! filter after another, so a few kilobytes of nested `FlateDecode` can
//! expand to gigabytes. [`measure`] runs the same filters as a pipeline of
//! small buffers and counts what every stage produces, stopping when the
//! budget is used up. The decoders follow hayro-syntax's rules; where they
//! stop on malformed data, hayro-syntax fails and discards the stream, so
//! the count is never too small. Only hayro-syntax's Flate decoder goes on
//! where a strict one stops (its fallback port of pdf.js), so malformed
//! Flate data is counted at the most any decoder can produce from it.
//!
//! Predictors (`/DecodeParms`) allocate a row of `Columns × Colors ×
//! BitsPerComponent / 8` bytes before they look at the data, with
//! arithmetic that overflows: such parameters abort the process. They are
//! refused beyond [`MAX_PREDICTOR_ROW`], with any limits.

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use super::meter::{Exceeded, Meter};

/// Longest predictor row accepted (bytes), with any limits.
pub(crate) const MAX_PREDICTOR_ROW: usize = 64 * 1024 * 1024;

/// Pieces a stage hands to the next one.
const CHUNK: usize = 32 * 1024;

/// Filters in a chain that are measured stage by stage; longer chains are
/// counted at their bound.
const MAX_STAGES: usize = 32;

/// A stream filter hayro-syntax knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    AsciiHex,
    Ascii85,
    Lzw,
    Flate,
    RunLength,
    Crypt,
    /// `DCTDecode`, `JPXDecode`, `JBIG2Decode`, `CCITTFaxDecode`: hayro-syntax
    /// does not decode streams with them where the budget applies.
    Image,
}

impl Filter {
    /// The filter a name selects, with the abbreviations hayro-syntax reads.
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

/// `/DecodeParms` of a Flate or LZW filter, typed like hayro-syntax reads
/// them: values that do not fit fall back to the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Params {
    pub(super) predictor: u8,
    pub(super) colors: u8,
    pub(super) bits: u8,
    pub(super) columns: usize,
    pub(super) early_change: bool,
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
    /// The row a predictor allocates, in bytes; `None` where hayro-syntax's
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
        (row <= MAX_PREDICTOR_ROW).then_some(row)
    }
}

/// Why a stream cannot be decoded within the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The budget is used up.
    Budget,
    /// Predictor parameters beyond [`MAX_PREDICTOR_ROW`] (a fixed bound).
    Predictor,
}

impl From<Exceeded> for Refusal {
    fn from(_: Exceeded) -> Self {
        Self::Budget
    }
}

/// Whether hayro-syntax hands the data out as it is: no filters, or only
/// decryption.
pub(super) fn is_copy(chain: &[(Filter, Params)]) -> bool {
    match chain.split_first() {
        None => true,
        Some(((Filter::Crypt, _), rest)) => rest.is_empty(),
        Some(_) => false,
    }
}

/// Decodes `raw` through `chain` (in order) and counts the bytes every
/// stage produces against `meter`; returns the decoded length. A chain with
/// an image filter is not decoded (hayro-syntax refuses it), and a `Crypt`
/// filter first is decryption, which keeps the length.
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
) -> Result<u64, Refusal> {
    if chain.iter().any(|(filter, _)| *filter == Filter::Image) {
        return Ok(0);
    }
    let chain = match chain.split_first() {
        Some(((Filter::Crypt, _), rest)) => rest,
        _ => chain,
    };
    // hayro-syntax cannot apply a later `Crypt`; it stops there.
    let chain = chain
        .iter()
        .position(|(filter, _)| *filter == Filter::Crypt)
        .map_or(chain, |crypt| chain.get(..crypt).unwrap_or_default());
    for (filter, params) in chain {
        if matches!(filter, Filter::Flate | Filter::Lzw) {
            let row = params.predictor_row().ok_or(Refusal::Predictor)?;
            meter.charge_bytes(row, 1)?;
        }
    }
    if chain.is_empty() {
        return Ok(0);
    }
    if chain.len() > MAX_STAGES {
        meter.charge(bound(raw.len(), chain))?;
        return Ok(0);
    }
    let mut stages: Vec<Box<dyn Stage>> = chain
        .iter()
        .map(|(filter, params)| stage(*filter, *params))
        .collect();
    let mut sink = Sink {
        meter,
        decoded: 0,
        collect,
    };
    let result = raw
        .chunks(CHUNK)
        .try_for_each(|piece| feed(&mut stages, piece, &mut sink))
        .and_then(|()| finish(&mut stages, &mut sink));
    let decoded = sink.decoded;
    match result {
        Ok(()) => Ok(decoded),
        Err(Stop::Exceeded) => Err(Refusal::Budget),
        Err(Stop::Irregular) => {
            meter.charge(bound(raw.len(), chain))?;
            Ok(decoded)
        }
    }
}

/// The most all stages of `chain` can produce from `raw` bytes.
fn bound(raw: usize, chain: &[(Filter, Params)]) -> u64 {
    let raw = u64::try_from(raw).unwrap_or(u64::MAX).saturating_add(1);
    let mut total = 0_u64;
    let mut stage = raw;
    for (filter, _) in chain {
        stage = stage.saturating_mul(filter.ratio()).saturating_add(64);
        total = total.saturating_add(stage);
    }
    total
}

fn stage(filter: Filter, params: Params) -> Box<dyn Stage> {
    match filter {
        Filter::AsciiHex => Box::new(AsciiHex::default()),
        Filter::Ascii85 => Box::new(Ascii85::default()),
        Filter::RunLength => Box::new(RunLength::default()),
        Filter::Lzw => Box::new(Lzw::new(params.early_change)),
        Filter::Flate => Box::new(Flate::default()),
        // Excluded by `measure`.
        Filter::Crypt | Filter::Image => Box::new(Ended),
    }
}

/// Why a pipeline stopped early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Exceeded,
    /// The data is malformed in a way hayro-syntax may read differently.
    Irregular,
}

impl From<Exceeded> for Stop {
    fn from(_: Exceeded) -> Self {
        Self::Exceeded
    }
}

type Emit<'e> = dyn FnMut(&[u8]) -> Result<(), Stop> + 'e;

/// One filter of a pipeline.
trait Stage {
    /// Decodes the next piece of input; output goes to `emit` in pieces of
    /// at most [`CHUNK`] bytes.
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop>;
    /// The input has ended.
    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop>;
}

/// Where the stages' output goes.
struct Sink<'m, 'c> {
    meter: &'m mut Meter,
    /// Bytes the last stage produced.
    decoded: u64,
    /// The last stage's output, where the caller reads it.
    collect: Option<&'c mut Vec<u8>>,
}

fn feed(stages: &mut [Box<dyn Stage>], input: &[u8], sink: &mut Sink<'_, '_>) -> Result<(), Stop> {
    let Some((first, rest)) = stages.split_first_mut() else {
        sink.decoded = sink
            .decoded
            .saturating_add(u64::try_from(input.len()).unwrap_or(u64::MAX));
        if let Some(collect) = sink.collect.as_mut() {
            collect.extend_from_slice(input);
        }
        return Ok(());
    };
    first.push(input, &mut |output| {
        sink.meter.charge_bytes(output.len(), 1)?;
        feed(rest, output, sink)
    })
}

fn finish(stages: &mut [Box<dyn Stage>], sink: &mut Sink<'_, '_>) -> Result<(), Stop> {
    let Some((first, rest)) = stages.split_first_mut() else {
        return Ok(());
    };
    first.finish(&mut |output| {
        sink.meter.charge_bytes(output.len(), 1)?;
        feed(rest, output, sink)
    })?;
    finish(rest, sink)
}

/// Collects output and hands it on in [`CHUNK`]s.
struct Out {
    buffer: Vec<u8>,
}

impl Out {
    fn new() -> Self {
        Self {
            buffer: Vec::with_capacity(CHUNK),
        }
    }

    fn push(&mut self, byte: u8, emit: &mut Emit<'_>) -> Result<(), Stop> {
        self.buffer.push(byte);
        if self.buffer.len() >= CHUNK {
            self.flush(emit)?;
        }
        Ok(())
    }

    fn extend(&mut self, bytes: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        for piece in bytes.chunks(CHUNK) {
            self.buffer.extend_from_slice(piece);
            if self.buffer.len() >= CHUNK {
                self.flush(emit)?;
            }
        }
        Ok(())
    }

    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if !self.buffer.is_empty() {
            emit(&self.buffer)?;
            self.buffer.clear();
        }
        Ok(())
    }
}

/// A stage that produces nothing.
struct Ended;

impl Stage for Ended {
    fn push(&mut self, _: &[u8], _: &mut Emit<'_>) -> Result<(), Stop> {
        Ok(())
    }

    fn finish(&mut self, _: &mut Emit<'_>) -> Result<(), Stop> {
        Ok(())
    }
}

/// `ASCIIHexDecode`: hex digit pairs up to `>`, white space skipped; other
/// characters fail.
#[derive(Default)]
struct AsciiHex {
    high: Option<u8>,
    done: bool,
}

impl Stage for AsciiHex {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::new();
        for &byte in input {
            if self.done {
                break;
            }
            if byte == b'>' {
                self.done = true;
                if let Some(high) = self.high.take() {
                    out.push(high << 4, emit)?;
                }
            } else if let Some(digit) = char::from(byte).to_digit(16) {
                let digit = u8::try_from(digit).unwrap_or_default();
                match self.high.take() {
                    Some(high) => out.push((high << 4) | digit, emit)?,
                    None => self.high = Some(digit),
                }
            } else if !super::lexer::is_white(byte) {
                self.done = true;
            }
        }
        out.flush(emit)
    }

    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if !self.done
            && let Some(high) = self.high.take()
        {
            emit(&[high << 4])?;
        }
        Ok(())
    }
}

/// `ASCII85Decode`: groups of five characters, `z` for four zeros, `~` ends;
/// other characters fail.
#[derive(Default)]
struct Ascii85 {
    group: Vec<u8>,
    done: bool,
}

impl Ascii85 {
    /// Decodes a complete or final group; `false` where hayro-syntax fails.
    fn flush(&mut self, out: &mut Out, emit: &mut Emit<'_>) -> Result<bool, Stop> {
        let length = self.group.len();
        if length == 0 {
            return Ok(true);
        }
        if length == 1 {
            return Ok(false);
        }
        let mut value = 0_u64;
        for index in 0..5 {
            let digit = self.group.get(index).copied().unwrap_or(b'u') - b'!';
            value = value * 85 + u64::from(digit);
        }
        self.group.clear();
        let Ok(value) = u32::try_from(value) else {
            return Ok(false);
        };
        out.extend(value.to_be_bytes().get(..length - 1).unwrap_or_default(), emit)?;
        Ok(true)
    }
}

impl Stage for Ascii85 {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::new();
        for &byte in input {
            if self.done {
                break;
            }
            match byte {
                _ if super::lexer::is_white(byte) => {}
                b'!'..=b'u' => {
                    self.group.push(byte);
                    if self.group.len() == 5 && !self.flush(&mut out, emit)? {
                        self.done = true;
                    }
                }
                b'z' => {
                    if self.flush(&mut out, emit)? {
                        out.extend(&[0; 4], emit)?;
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
            let mut out = Out::new();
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
        let mut out = Out::new();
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
                    out.extend(rest.get(..taken).unwrap_or_default(), emit)?;
                    rest = rest.get(taken..).unwrap_or_default();
                    self.state = if taken == count {
                        Run::Length
                    } else {
                        Run::Literal(count - taken)
                    };
                }
                Run::Repeat(count) => {
                    rest = tail;
                    for _ in 0..count {
                        out.push(byte, emit)?;
                    }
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

/// `LZWDecode` with hayro-syntax's table: codes of 9 to 12 bits, at most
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

    /// Handles one code; `false` where hayro-syntax stops.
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
                    out.extend(&self.scratch, emit)?;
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
                    out.extend(&self.scratch, emit)?;
                } else {
                    return Ok(false);
                }
                self.previous = Some(code);
            }
        }
        Ok(true)
    }
}

impl Stage for Lzw {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        let mut out = Out::new();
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
                let code = u16::try_from((self.bits >> shift) & ((1 << length) - 1))
                    .unwrap_or(LZW_END);
                self.bit_count = shift;
                self.bits &= (1 << shift) - 1;
                if !self.code(code, &mut out, emit)? {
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

/// `FlateDecode`: zlib data (its header recognized like hayro-syntax does,
/// the checksum ignored) or raw deflate data.
#[derive(Default)]
struct Flate {
    state: Option<Box<InflateState>>,
    /// The first bytes, until the header can be recognized.
    head: Vec<u8>,
    done: bool,
}

impl Flate {
    fn inflate(&mut self, mut input: &[u8], emit: &mut Emit<'_>, last: bool) -> Result<(), Stop> {
        let Some(state) = self.state.as_mut() else {
            return Ok(());
        };
        let mut output = vec![0_u8; CHUNK];
        let flush = if last { MZFlush::Finish } else { MZFlush::None };
        loop {
            let result = inflate(state, input, &mut output, flush);
            input = input.get(result.bytes_consumed..).unwrap_or_default();
            if result.bytes_written > 0 {
                emit(output.get(..result.bytes_written).unwrap_or_default())?;
            }
            match result.status {
                Ok(MZStatus::StreamEnd) => {
                    self.done = true;
                    return Ok(());
                }
                Ok(MZStatus::Ok) if result.bytes_consumed > 0 || result.bytes_written > 0 => {}
                // More input is needed (or there is none: a truncated stream
                // ends with what it decoded, as in hayro-syntax).
                Ok(_) | Err(MZError::Buf) => return Ok(()),
                Err(_) => return Err(Stop::Irregular),
            }
        }
    }
}

impl Stage for Flate {
    fn push(&mut self, input: &[u8], emit: &mut Emit<'_>) -> Result<(), Stop> {
        if self.done {
            return Ok(());
        }
        if self.state.is_some() {
            return self.inflate(input, emit, false);
        }
        self.head.extend_from_slice(input);
        if self.head.len() < 2 {
            return Ok(());
        }
        self.start();
        let head = std::mem::take(&mut self.head);
        let skip = if is_zlib_header(&head) { 2 } else { 0 };
        self.inflate(head.get(skip..).unwrap_or_default(), emit, false)
    }

    fn finish(&mut self, emit: &mut Emit<'_>) -> Result<(), Stop> {
        if self.done {
            return Ok(());
        }
        if self.state.is_none() {
            // Fewer than two bytes: raw deflate data.
            self.start();
            let head = std::mem::take(&mut self.head);
            return self.inflate(&head, emit, true);
        }
        self.inflate(&[], emit, true)
    }
}

impl Flate {
    fn start(&mut self) {
        self.state = Some(InflateState::new_boxed(DataFormat::Raw));
    }
}

/// hayro-syntax's test for a zlib header in front of deflate data.
fn is_zlib_header(data: &[u8]) -> bool {
    let (Some(&cmf), Some(&flg)) = (data.first(), data.get(1)) else {
        return false;
    };
    cmf & 0x0F == 0x08 && ((u16::from(cmf) << 8) | u16::from(flg)) % 31 == 0 && flg & 0x20 == 0
}
