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
pub(crate) fn find_needle(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let (&first, rest) = needle.split_first()?;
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
