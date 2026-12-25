//! Byte buffers and searches in bytes.

pub(crate) trait ByteBuf: Default {
    fn with_capacity(capacity: usize) -> Self;
    fn push(&mut self, byte: u8);
}

impl ByteBuf for Vec<u8> {
    fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity(capacity)
    }

    fn push(&mut self, byte: u8) {
        Self::push(self, byte);
    }
}

/// The offset of the first occurrence of `needle` in `haystack`.
///
/// An empty needle occurs at offset 0, like with `memchr::memmem::find` (which this replaces)
/// and `str::find`.
pub(crate) fn find_needle(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let Some((&first, rest)) = needle.split_first() else {
        return Some(0);
    };
    let mut start = 0;
    while let Some(offset) = haystack
        .get(start..)?
        .iter()
        .position(|&byte| byte == first)
    {
        let at = start + offset;
        // Past the end, no later occurrence fits either.
        if haystack.get(at + 1..at + needle.len())? == rest {
            return Some(at);
        }
        start = at + 1;
    }
    None
}

#[cfg(test)]
mod tests;
