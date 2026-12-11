//! Small hand-built codestreams for the edge-case tests of the decoder and the PDF filter.
//!
//! Every tile has one tile-part. Code-blocks are 64 × 64 unless set otherwise, so an image of
//! up to that size without decomposition levels has a single code-block per component, whose
//! packet [`packet`] writes.

/// A codestream with one quality layer in LRCP order and the 5/3 wavelet by default.
pub(crate) struct Builder {
    width: u32,
    height: u32,
    tile_size: Option<(u32, u32)>,
    components: u16,
    precision: u8,
    precisions: Vec<u8>,
    levels: u8,
    layers: u16,
    reversible: bool,
    mct: bool,
    coding_style: u8,
    code_block_exponent: u8,
    guard_bits: u8,
    exponent: Option<u8>,
    tile_parts: Vec<(u16, Vec<u8>, Vec<u8>)>,
}

impl Builder {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            tile_size: None,
            components: 1,
            precision: 8,
            precisions: Vec::new(),
            levels: 0,
            layers: 1,
            reversible: true,
            mct: false,
            coding_style: 0,
            code_block_exponent: 6,
            guard_bits: 2,
            exponent: None,
            tile_parts: Vec::new(),
        }
    }

    pub(crate) fn precision(mut self, precision: u8) -> Self {
        self.precision = precision;
        self
    }

    /// The precision of each component, instead of the same for all.
    pub(crate) fn precisions(mut self, precisions: &[u8]) -> Self {
        self.precisions = precisions.to_vec();
        self.components = precisions.len() as u16;
        self
    }

    pub(crate) fn components(mut self, components: u16) -> Self {
        self.components = components;
        self
    }

    pub(crate) fn tile_size(mut self, width: u32, height: u32) -> Self {
        self.tile_size = Some((width, height));
        self
    }

    pub(crate) fn levels(mut self, levels: u8) -> Self {
        self.levels = levels;
        self
    }

    pub(crate) fn layers(mut self, layers: u16) -> Self {
        self.layers = layers;
        self
    }

    pub(crate) fn irreversible(mut self) -> Self {
        self.reversible = false;
        self
    }

    pub(crate) fn mct(mut self, mct: bool) -> Self {
        self.mct = mct;
        self
    }

    /// The `Scod` flags of the main COD marker.
    pub(crate) fn coding_style(mut self, coding_style: u8) -> Self {
        self.coding_style = coding_style;
        self
    }

    /// The code-block width and height as a power of two.
    pub(crate) fn code_block_exponent(mut self, exponent: u8) -> Self {
        self.code_block_exponent = exponent;
        self
    }

    pub(crate) fn guard_bits(mut self, guard_bits: u8) -> Self {
        self.guard_bits = guard_bits;
        self
    }

    /// The exponent of every sub-band instead of the precision plus the band's gain.
    pub(crate) fn exponent(mut self, exponent: u8) -> Self {
        self.exponent = Some(exponent);
        self
    }

    /// A tile-part with the given marker segments in its header and the given packet data.
    /// Without any, every tile gets an empty tile-part.
    pub(crate) fn tile_part(mut self, tile: u16, header: Vec<u8>, body: Vec<u8>) -> Self {
        self.tile_parts.push((tile, header, body));
        self
    }

    /// A COD marker segment with the builder's parameters and the given overrides.
    pub(crate) fn cod(&self, coding_style: u8, mct: bool, reversible: bool) -> Vec<u8> {
        let mut out = Vec::new();
        put_u16(&mut out, 0xFF52);
        put_u16(&mut out, 12);
        out.push(coding_style);
        out.push(0);
        put_u16(&mut out, self.layers);
        out.push(u8::from(mct));
        self.push_coding_parameters(&mut out, reversible);
        out
    }

    /// A COC marker segment for one component, with the builder's parameters.
    pub(crate) fn coc(&self, component: u8, reversible: bool) -> Vec<u8> {
        let mut out = Vec::new();
        put_u16(&mut out, 0xFF53);
        put_u16(&mut out, 9);
        out.push(component);
        out.push(0);
        self.push_coding_parameters(&mut out, reversible);
        out
    }

    fn push_coding_parameters(&self, out: &mut Vec<u8>, reversible: bool) {
        out.push(self.levels);
        out.push(self.code_block_exponent - 2);
        out.push(self.code_block_exponent - 2);
        out.push(0);
        out.push(u8::from(reversible));
    }

    pub(crate) fn build(&self) -> Vec<u8> {
        let (tile_width, tile_height) = self.tile_size.unwrap_or((self.width, self.height));
        let mut out = vec![0xFF, 0x4F];

        // SIZ.
        put_u16(&mut out, 0xFF51);
        put_u16(&mut out, 38 + 3 * self.components);
        put_u16(&mut out, 0);
        for value in [
            self.width,
            self.height,
            0,
            0,
            tile_width,
            tile_height,
            0,
            0,
        ] {
            put_u32(&mut out, value);
        }
        put_u16(&mut out, self.components);
        for component in 0..usize::from(self.components) {
            let precision = self.precisions.get(component).unwrap_or(&self.precision);
            out.extend([precision - 1, 1, 1]);
        }

        out.extend(self.cod(self.coding_style, self.mct, self.reversible));

        // QCD without quantization: one exponent for the LL band and three per level.
        let gains = std::iter::once(0).chain((0..self.levels).flat_map(|_| [1, 1, 2]));
        put_u16(&mut out, 0xFF5C);
        put_u16(&mut out, 3 + 1 + 3 * u16::from(self.levels));
        out.push(self.guard_bits << 5);
        for gain in gains {
            out.push(self.exponent.unwrap_or(self.precision + gain) << 3);
        }

        let tiles_x = self.width.div_ceil(tile_width);
        let tiles_y = self.height.div_ceil(tile_height);
        let empty = (0..tiles_x * tiles_y)
            .map(|tile| (tile as u16, Vec::new(), Vec::new()))
            .collect::<Vec<_>>();
        let tile_parts = if self.tile_parts.is_empty() {
            &empty
        } else {
            &self.tile_parts
        };

        for (tile, header, body) in tile_parts {
            put_u16(&mut out, 0xFF90);
            put_u16(&mut out, 10);
            put_u16(&mut out, *tile);
            put_u32(&mut out, (14 + header.len() + body.len()) as u32);
            out.extend([0, 1]);
            out.extend(header);
            put_u16(&mut out, 0xFF93);
            out.extend(body);
        }

        put_u16(&mut out, 0xFFD9);
        out
    }
}

/// A packet that includes the single code-block of its precinct for the first time, with no
/// missing bitplanes and one coding pass over `data` (at most seven bytes).
pub(crate) fn packet(data: &[u8]) -> Vec<u8> {
    assert!(data.len() < 8, "the length has three bits");

    // Non-empty, included in this layer, no missing bitplanes, one pass, no Lblock increment,
    // then the length in Lblock = 3 bits.
    let mut out = vec![0b1110_0000 | data.len() as u8];
    out.extend(data);
    out
}

/// An empty packet.
pub(crate) fn empty_packet() -> Vec<u8> {
    vec![0]
}

/// A JP2 file with the given boxes in its header box.
pub(crate) fn jp2(codestream: &[u8], header_boxes: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut header = Vec::new();
    for (box_type, content) in header_boxes {
        header.extend(jp2_box(box_type, content));
    }

    let mut out = jp2_box(b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]);
    out.extend(jp2_box(b"ftyp", b"jp2 \0\0\0\0jp2 "));
    out.extend(jp2_box(b"jp2h", &header));
    out.extend(jp2_box(b"jp2c", codestream));
    out
}

/// An image header box for the given components.
pub(crate) fn ihdr(components: u16, precision: u8) -> (&'static [u8; 4], Vec<u8>) {
    let mut ihdr = Vec::new();
    put_u32(&mut ihdr, 1);
    put_u32(&mut ihdr, 1);
    put_u16(&mut ihdr, components);
    ihdr.extend([precision - 1, 7, 0, 0]);
    (b"ihdr", ihdr)
}

/// A colour specification box with an enumerated colour space.
pub(crate) fn colr_enumerated(colour_space: u32) -> (&'static [u8; 4], Vec<u8>) {
    let mut colr = vec![1, 0, 0];
    put_u32(&mut colr, colour_space);
    (b"colr", colr)
}

/// A colour specification box with an ICC profile of the given method and signature.
pub(crate) fn colr_icc(method: u8, signature: &[u8; 4]) -> (&'static [u8; 4], Vec<u8>) {
    let mut colr = vec![method, 0, 0];
    let mut profile = vec![0; 128];
    profile[16..20].copy_from_slice(signature);
    colr.extend(profile);
    (b"colr", colr)
}

/// A channel definition box with a `(type, association)` pair for each channel in order.
pub(crate) fn cdef(channels: &[(u16, u16)]) -> (&'static [u8; 4], Vec<u8>) {
    let mut cdef = Vec::new();
    put_u16(&mut cdef, channels.len() as u16);
    for (index, (channel_type, association)) in channels.iter().enumerate() {
        put_u16(&mut cdef, index as u16);
        put_u16(&mut cdef, *channel_type);
        put_u16(&mut cdef, *association);
    }
    (b"cdef", cdef)
}

/// A palette box of 8-bit entries with a component mapping of the first component to it.
pub(crate) fn palette(entries: u16, columns: u8) -> [(&'static [u8; 4], Vec<u8>); 2] {
    let mut pclr = Vec::new();
    put_u16(&mut pclr, entries);
    pclr.push(columns);
    pclr.extend(std::iter::repeat_n(7, usize::from(columns)));
    pclr.extend(std::iter::repeat_n(0x80, usize::from(entries) * usize::from(columns)));

    let mut cmap = Vec::new();
    for column in 0..columns {
        put_u16(&mut cmap, 0);
        cmap.extend([1, column]);
    }

    [(b"pclr", pclr), (b"cmap", cmap)]
}

/// A JP2 file of a two-component codestream: gray and opacity.
pub(crate) fn jp2_gray_with_alpha(codestream: &[u8], precision: u8) -> Vec<u8> {
    jp2(
        codestream,
        &[
            ihdr(2, precision),
            colr_enumerated(17),
            cdef(&[(0, 1), (1, 0)]),
        ],
    )
}

fn jp2_box(box_type: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + content.len());
    put_u32(&mut out, 8 + content.len() as u32);
    out.extend(box_type);
    out.extend(content);
    out
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_be_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_be_bytes());
}
