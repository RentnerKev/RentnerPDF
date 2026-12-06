//! Byte-valued Unicode properties with shared page layouts.

pub(super) struct Property {
    pub(super) shift: u8,
    pub(super) pages: &'static [u8],
    pub(super) blocks: &'static [u8],
    /// Change points start at U+10000. The property is in the low byte.
    pub(super) supplementary: &'static [u32],
}

impl Property {
    #[inline]
    pub(super) fn latin1(&self, byte: u8) -> u8 {
        self.blocks[usize::from(byte)]
    }

    #[inline]
    pub(super) fn get(&self, character: char) -> u8 {
        let code = u32::from(character);
        if let Ok(byte) = u8::try_from(code) {
            return self.latin1(byte);
        }
        if code < 0x10000 {
            let code = code as usize;
            let block = usize::from(self.pages[code >> self.shift]);
            let within = code & ((1 << self.shift) - 1);
            return self.blocks[(block << self.shift) | within];
        }
        let end = self
            .supplementary
            .partition_point(|&entry| entry >> 8 <= code);
        self.supplementary[end - 1] as u8
    }
}
