//! The packed point numbers and deltas of a tuple.

use crate::fonts::sfnt::ReadError;
use crate::fonts::sfnt::fixed::{Fixed, Point};
use crate::fonts::sfnt::read::{Cursor, read};

/// Packed point numbers.
#[derive(Clone, Copy)]
pub(super) struct PackedPoints<'a>(pub(super) &'a [u8]);

impl<'a> PackedPoints<'a> {
    /// The point numbers at the front of `data` and the data after them.
    pub(super) fn split_off_front(data: &'a [u8]) -> (Self, &'a [u8]) {
        let this = Self(data);
        let rest = data.get(this.total_len()..).unwrap_or_default();
        (this, rest)
    }

    /// The number of points (0 for all points) and the size of the count.
    fn count_and_count_len(&self) -> (u16, usize) {
        match read::<u8>(self.0, 0).unwrap_or(0) {
            0 => (0, 1),
            count @ 1..=127 => (u16::from(count), 1),
            _ => (read::<u16>(self.0, 0).unwrap_or_default() & 0x7FFF, 2),
        }
    }

    pub(super) fn count(&self) -> u16 {
        self.count_and_count_len().0
    }

    /// The size of the point numbers, up to a missing run.
    fn total_len(&self) -> usize {
        let (count, mut len) = self.count_and_count_len();
        if count == 0 {
            return len;
        }
        let mut cursor = Cursor::new(self.0);
        cursor.advance(len);
        let mut seen = 0u16;
        while seen < count {
            let Some((run, words)) = read_point_control(&mut cursor) else {
                return len;
            };
            let run_len = (1 + usize::from(words)) * usize::from(run);
            len += run_len + 1;
            cursor.advance(run_len);
            seen += u16::from(run);
        }
        len
    }

    /// The point numbers; with a count of 0 all numbers from 0 up.
    pub(super) fn iter(self) -> impl Iterator<Item = u16> + 'a {
        let (count, len) = self.count_and_count_len();
        let mut cursor = Cursor::new(self.0);
        cursor.advance(len);
        let mut seen = 0u16;
        let mut last = 0u16;
        let mut run_remaining = 0u8;
        let mut words = false;
        std::iter::from_fn(move || {
            if count == 0 {
                let result = last;
                last = last.checked_add(1)?;
                return Some(result);
            }
            if seen == count {
                return None;
            }
            seen += 1;
            while run_remaining == 0 {
                (run_remaining, words) = read_point_control(&mut cursor)?;
            }
            run_remaining -= 1;
            let step = if words {
                cursor.read::<u16>()?
            } else {
                u16::from(cursor.read::<u8>()?)
            };
            last = last.checked_add(step)?;
            Some(last)
        })
    }
}

/// The count and whether the numbers are words, of a run of point numbers.
fn read_point_control(cursor: &mut Cursor<'_>) -> Option<(u8, bool)> {
    let control: u8 = cursor.read()?;
    Some(((control & 0x7F) + 1, control & 0x80 != 0))
}

const DELTAS_ARE_ZERO: u8 = 0x80;
const DELTAS_ARE_WORDS: u8 = 0x40;
const DELTA_RUN_COUNT_MASK: u8 = 0x3F;

/// The type of the deltas of a run: its size in bytes, 0 for zeros.
fn run_size(control: u8) -> usize {
    match (
        control & DELTAS_ARE_ZERO != 0,
        control & DELTAS_ARE_WORDS != 0,
    ) {
        (false, false) => 1,
        (false, true) => 2,
        (true, false) => 0,
        (true, true) => 4,
    }
}

/// The number of deltas in all runs that the data holds.
pub(super) fn count_all_deltas(data: &[u8]) -> usize {
    let mut count = 0;
    let mut offset = 0usize;
    while let Some(control) = read::<u8>(data, offset) {
        let run = usize::from(control & DELTA_RUN_COUNT_MASK) + 1;
        count += run;
        offset += run * run_size(control) + 1;
    }
    count
}

/// Packed deltas, up to a limit.
pub(super) struct DeltaRuns<'a> {
    limit: Option<usize>,
    remaining: u8,
    size: usize,
    cursor: Cursor<'a>,
}

impl<'a> DeltaRuns<'a> {
    pub(super) fn new(cursor: Cursor<'a>, limit: Option<usize>) -> Self {
        Self {
            limit,
            remaining: 0,
            size: 1,
            cursor,
        }
    }

    fn read_control(&mut self) -> Option<()> {
        self.remaining = 0;
        let control: u8 = self.cursor.read()?;
        self.size = run_size(control);
        self.remaining = (control & DELTA_RUN_COUNT_MASK) + 1;
        Some(())
    }

    /// Skips `n` deltas; a skip past the data leaves no deltas.
    pub(super) fn skip_fast(mut self, n: usize) -> Self {
        let mut wanted = n;
        let mut remaining = usize::from(self.remaining);
        let mut size = self.size;
        loop {
            if wanted > remaining {
                self.cursor.advance(remaining * size);
                wanted -= remaining;
                if self.read_control().is_none() {
                    self.limit = Some(0);
                    break;
                }
                remaining = usize::from(self.remaining);
                size = self.size;
                continue;
            }
            self.remaining -= wanted as u8;
            self.cursor.advance(wanted * size);
            if let Some(limit) = self.limit.as_mut() {
                *limit = limit.saturating_sub(n);
            }
            break;
        }
        self
    }
}

impl Iterator for DeltaRuns<'_> {
    type Item = i32;

    fn next(&mut self) -> Option<i32> {
        if let Some(limit) = self.limit {
            if limit == 0 {
                return None;
            }
            self.limit = Some(limit - 1);
        }
        if self.remaining == 0 {
            self.read_control()?;
        }
        self.remaining -= 1;
        match self.size {
            0 => Some(0),
            1 => self.cursor.read::<i8>().map(i32::from),
            2 => self.cursor.read::<i16>().map(i32::from),
            _ => self.cursor.read::<i32>(),
        }
    }
}

/// Reads runs of deltas for all of `deltas`; an error if a run goes past
/// them or the data ends.
pub(super) fn read_dense_deltas(
    cursor: &mut Cursor<'_>,
    deltas: &mut [Point<Fixed>],
    mut f: impl FnMut(&mut Point<Fixed>, i32),
) -> Result<(), ReadError> {
    let count = deltas.len();
    let mut cur = 0;
    while cur < count {
        let control: u8 = cursor.read().ok_or(ReadError::OutOfBounds)?;
        let size = run_size(control);
        let run = usize::from(control & DELTA_RUN_COUNT_MASK) + 1;
        let targets = deltas
            .get_mut(cur..cur + run)
            .ok_or(ReadError::OutOfBounds)?;
        if size != 0 {
            let values = cursor
                .read_bytes(run * size)
                .ok_or(ReadError::OutOfBounds)?;
            for (target, value) in targets.iter_mut().zip(values.chunks_exact(size)) {
                f(target, packed_delta(value));
            }
        }
        cur += run;
    }
    Ok(())
}

/// Reads `count` deltas for the point numbers; an error if a run of zeros
/// has more deltas than point numbers or the data ends.
pub(super) fn read_sparse_deltas(
    cursor: &mut Cursor<'_>,
    points: &PackedPoints<'_>,
    count: usize,
    mut f: impl FnMut(usize, i32),
) -> Result<(), ReadError> {
    let mut cur = 0;
    let mut points = points.iter().map(usize::from);
    while cur < count {
        let control: u8 = cursor.read().ok_or(ReadError::OutOfBounds)?;
        let size = run_size(control);
        let run = usize::from(control & DELTA_RUN_COUNT_MASK) + 1;
        if size == 0 {
            for _ in 0..run {
                let point = points.next().ok_or(ReadError::OutOfBounds)?;
                f(point, 0);
            }
        } else {
            let values = cursor
                .read_bytes(run * size)
                .ok_or(ReadError::OutOfBounds)?;
            for (value, point) in values.chunks_exact(size).zip(points.by_ref()) {
                f(point, packed_delta(value));
            }
        }
        cur += run;
    }
    Ok(())
}

/// A delta of 1, 2 or 4 bytes.
fn packed_delta(bytes: &[u8]) -> i32 {
    match *bytes {
        [b] => i32::from(b as i8),
        [b0, b1] => i32::from(i16::from_be_bytes([b0, b1])),
        [b0, b1, b2, b3] => i32::from_be_bytes([b0, b1, b2, b3]),
        _ => 0,
    }
}
