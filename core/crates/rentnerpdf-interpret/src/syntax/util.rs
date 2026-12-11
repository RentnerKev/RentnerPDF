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
mod tests {
    use super::find_needle;

    #[test]
    fn find_needle_finds_the_first_occurrence() {
        assert_eq!(find_needle(b"EI EI", b"EI"), Some(0));
        assert_eq!(find_needle(b"xEIEI", b"EI"), Some(1));
        assert_eq!(find_needle(b"EEI", b"EI"), Some(1));
        assert_eq!(find_needle(b"endstreaendstream", b"endstream"), Some(8));
        assert_eq!(find_needle(b"BI", b"B"), Some(0));
    }

    #[test]
    fn find_needle_without_a_match() {
        assert_eq!(find_needle(b"", b"EI"), None);
        assert_eq!(find_needle(b"E", b"EI"), None);
        assert_eq!(find_needle(b"xxE", b"EI"), None);
        assert_eq!(find_needle(b"endstrea", b"endstream"), None);
    }

    #[test]
    fn find_needle_with_an_empty_needle() {
        assert_eq!(find_needle(b"abc", b""), Some(0));
        assert_eq!(find_needle(b"", b""), Some(0));
    }
}
