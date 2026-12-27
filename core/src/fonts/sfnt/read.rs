//! Bounds-checked reads of big-endian values from font data.

use std::marker::PhantomData;

/// A big-endian scalar in font data.
pub(crate) trait Scalar: Copy + Default {
    /// The size in bytes.
    const SIZE: usize;

    /// The value of the first `SIZE` bytes, which `bytes` must hold.
    fn from_be(bytes: &[u8]) -> Option<Self>;
}

macro_rules! scalars {
    ($($type:ty),+) => {
        $(impl Scalar for $type {
            const SIZE: usize = size_of::<$type>();

            fn from_be(bytes: &[u8]) -> Option<Self> {
                Some(Self::from_be_bytes(bytes.get(..Self::SIZE)?.try_into().ok()?))
            }
        })+
    };
}

scalars!(u8, i8, u16, i16, u32, i32);

/// The scalar at `offset`, or `None` past the end of `data`.
pub(crate) fn read<T: Scalar>(data: &[u8], offset: usize) -> Option<T> {
    T::from_be(data.get(offset..offset.checked_add(T::SIZE)?)?)
}

/// A field of a record or of a table whose minimum size was checked: the
/// scalar at `offset`, or zero past the end of `data`.
pub(crate) fn field<T: Scalar>(data: &[u8], offset: usize) -> T {
    read(data, offset).unwrap_or_default()
}

/// The `count * size` bytes from `offset`: all of them, or none if they
/// don't fit. Fonts declare the length of their arrays; an array that runs
/// past its table is read as empty rather than cut short.
pub(crate) fn bytes(data: &[u8], offset: usize, count: usize, size: usize) -> &[u8] {
    count
        .checked_mul(size)
        .and_then(|len| data.get(offset..offset.checked_add(len)?))
        .unwrap_or_default()
}

/// An array of scalars, read with [`bytes`].
#[derive(Clone, Copy)]
pub(crate) struct Array<'a, T> {
    bytes: &'a [u8],
    marker: PhantomData<T>,
}

impl<'a, T: Scalar> Array<'a, T> {
    pub(crate) fn new(data: &'a [u8], offset: usize, count: usize) -> Self {
        Self {
            bytes: bytes(data, offset, count, T::SIZE),
            marker: PhantomData,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.bytes.len() / T::SIZE
    }

    pub(crate) fn get(&self, index: usize) -> Option<T> {
        read(self.bytes, index.checked_mul(T::SIZE)?)
    }
}

/// An array of fixed-size records, read with [`bytes`].
#[derive(Clone, Copy, Default)]
pub(crate) struct Records<'a> {
    bytes: &'a [u8],
    size: usize,
}

impl<'a> Records<'a> {
    pub(crate) fn new(data: &'a [u8], offset: usize, count: usize, size: usize) -> Self {
        Self {
            bytes: bytes(data, offset, count, size),
            size,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.bytes.len().checked_div(self.size).unwrap_or(0)
    }

    /// The bytes of the record at `index`.
    pub(crate) fn get(&self, index: usize) -> Option<&'a [u8]> {
        let start = index.checked_mul(self.size)?;
        self.bytes.get(start..start.checked_add(self.size)?)
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = &'a [u8]> + Clone {
        self.bytes.chunks_exact(self.size.max(1))
    }
}

/// A reading position in font data, with the semantics of `read-fonts`'
/// cursor: every read moves the position, also one that fails.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The scalar at the position, which moves past it.
    pub(crate) fn read<T: Scalar>(&mut self) -> Option<T> {
        let value = read(self.data, self.pos);
        self.advance(T::SIZE);
        value
    }

    /// The next `len` bytes, all or none, and the position moves past them;
    /// a length that overflows moves nothing.
    pub(crate) fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end);
        self.advance(len);
        bytes
    }

    /// The bytes from the position on; `None` past the end of the data.
    pub(crate) fn rest(&self) -> Option<&'a [u8]> {
        self.data.get(self.pos..)
    }

    pub(crate) fn has_remaining(&self) -> bool {
        self.pos < self.data.len()
    }

    pub(crate) fn advance(&mut self, len: usize) {
        self.pos = self.pos.saturating_add(len);
    }
}
