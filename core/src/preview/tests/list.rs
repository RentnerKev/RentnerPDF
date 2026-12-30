//! A reader of the draw list for tests, independent of the browser's.

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Op {
    Rect,
    Fill,
    Stroke,
    Glyphs {
        text: String,
        ids: Vec<u32>,
        /// The place of the text in a transform.
        area: Option<[f32; 5]>,
    },
    Push,
    Pop,
    Resource(usize),
    /// A repeated resource with the steps to the next ones.
    Tiles(usize, [f32; 2]),
    Gradient(u8),
    /// The deviation of the blur.
    Shadow(f32),
    Picture,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Link {
    Uri(String),
    Page(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Element {
    pub(super) rect: [f32; 4],
    /// Of a turned element.
    pub(super) shape: Option<[f32; 6]>,
    pub(super) id: Option<String>,
    pub(super) dataset: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Content {
    pub(super) fonts: Vec<u64>,
    pub(super) resources: Vec<u128>,
    pub(super) ops: Vec<Op>,
    pub(super) links: Vec<Link>,
    pub(super) elements: Vec<Element>,
    /// Names and values.
    pub(super) fields: Vec<(String, String)>,
    /// Text inside of SVG images.
    pub(super) texts: Vec<String>,
    /// The rectangle and the text of each note.
    pub(super) comments: Vec<([f32; 4], String)>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Page {
    pub(super) index: usize,
    pub(super) hash: u64,
    pub(super) content: Option<Content>,
}

impl Page {
    pub(super) fn text(&self) -> String {
        let ops = self
            .content
            .as_ref()
            .map_or(&[][..], |content| &content.ops);
        ops.iter()
            .filter_map(|op| match op {
                Op::Glyphs { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct List {
    pub(super) sizes: Vec<(usize, f32, f32)>,
    pub(super) outline_hash: u64,
    /// Title, level and page.
    pub(super) outline: Option<Vec<(String, u8, usize)>>,
    pub(super) fonts: Vec<(u64, Vec<u16>)>,
    /// Hash, kind and bytes.
    pub(super) resources: Vec<(u128, u8, Vec<u8>)>,
    pub(super) pages: Vec<Page>,
}

impl List {
    pub(super) fn read(bytes: &[u8]) -> Self {
        let mut reader = Reader(bytes);
        assert_eq!(reader.take(6), b"RPDL\x03\0");
        let sizes = reader.list(|reader| (reader.count(), reader.f32(), reader.f32()));
        let outline_hash = u64::from_le_bytes(reader.array());
        let outline = (reader.u8() == 1).then(|| {
            reader.list(|reader| {
                let entry = (reader.string(), reader.u8(), reader.count());
                reader.f32s(2);
                entry
            })
        });
        let fonts = reader.list(|reader| {
            let key = u64::from_le_bytes(reader.array());
            reader.f32s(3);
            let glyphs = reader.list(|reader| {
                let id = u16::try_from(reader.count()).expect("a glyph ID");
                let elements = reader.count();
                reader.u8();
                for _ in 0..elements {
                    let points = [1, 1, 2, 3, 0][usize::from(reader.u8())];
                    for _ in 0..2 * points {
                        reader.count();
                    }
                }
                id
            });
            (key, glyphs)
        });
        let resources = reader.list(|reader| {
            let hash = u128::from_le_bytes(reader.array());
            (hash, reader.u8(), reader.block().to_vec())
        });
        let pages = reader.list(|reader| Page {
            index: reader.count(),
            hash: u64::from_le_bytes(reader.array()),
            content: (reader.u8() == 1).then(|| Content::read(reader.block())),
        });
        assert!(reader.0.is_empty(), "trailing bytes");
        Self {
            sizes,
            outline_hash,
            outline,
            fonts,
            resources,
            pages,
        }
    }
}

/// The natural size and operations of a graphic.
pub(super) fn graphic(bytes: &[u8]) -> ((f32, f32), Vec<Op>) {
    let mut reader = Reader(bytes);
    let size = (reader.f32(), reader.f32());
    reader.f32s(4);
    (size, ops(reader.0))
}

impl Content {
    fn read(bytes: &[u8]) -> Self {
        let mut reader = Reader(bytes);
        let content = Self {
            fonts: reader.list(|reader| u64::from_le_bytes(reader.array())),
            resources: reader.list(|reader| u128::from_le_bytes(reader.array())),
            ops: ops(reader.block()),
            links: reader.list(|reader| {
                reader.f32s(4);
                match reader.u8() {
                    0 => Link::Uri(reader.string()),
                    _ => {
                        let page = reader.count();
                        reader.f32s(2);
                        Link::Page(page)
                    }
                }
            }),
            elements: reader.list(|reader| {
                let rect = std::array::from_fn(|_| reader.f32());
                let flags = reader.u8();
                Element {
                    rect,
                    id: (flags & 1 != 0).then(|| reader.string()),
                    shape: (flags & 2 != 0).then(|| std::array::from_fn(|_| reader.f32())),
                    dataset: reader.list(|reader| (reader.string(), reader.string())),
                }
            }),
            fields: reader.list(|reader| {
                reader.f32s(4);
                let name = reader.string();
                reader.string();
                let value = match reader.u8() {
                    0 => reader.string(),
                    _ => reader.u8().to_string(),
                };
                (name, value)
            }),
            texts: reader.list(|reader| {
                reader.f32s(5);
                reader.string()
            }),
            comments: reader.list(|reader| {
                let rect = std::array::from_fn(|_| reader.f32());
                (rect, reader.string())
            }),
        };
        assert!(reader.0.is_empty(), "trailing bytes in a page");
        content
    }
}

fn ops(bytes: &[u8]) -> Vec<Op> {
    let mut reader = Reader(bytes);
    let mut ops = Vec::new();
    let mut depth = 0_usize;
    while !reader.0.is_empty() {
        let op = match reader.u8() {
            1 => {
                reader.f32s(4);
                reader.take(4);
                Op::Rect
            }
            2 => {
                reader.take(5);
                reader.path();
                Op::Fill
            }
            3 => {
                reader.stroke_style();
                reader.take(4);
                reader.path();
                Op::Stroke
            }
            4 => reader.glyphs(),
            5 => {
                reader.u8();
                reader.path();
                Op::Push
            }
            6 => {
                reader.f32s(6);
                Op::Push
            }
            7 => {
                reader.f32();
                Op::Push
            }
            8 => Op::Pop,
            9 => {
                let index = reader.count();
                reader.f32s(4);
                Op::Resource(index)
            }
            code @ (10 | 11) => {
                if code == 10 {
                    reader.u8();
                } else {
                    reader.stroke_style();
                }
                reader.f32s(7);
                reader.u8();
                let kind = reader.u8();
                reader.f32s([4, 6, 4][usize::from(kind)]);
                reader.list(|reader| {
                    reader.f32();
                    reader.take(4);
                });
                reader.path();
                Op::Gradient(kind)
            }
            12 => {
                super::list::ops(reader.block());
                Op::Push
            }
            13 => {
                reader.f32s(4);
                reader.block();
                Op::Picture
            }
            14 => {
                assert!(reader.u8() < 16, "a blend mode");
                Op::Push
            }
            15 => {
                reader.f32s(2);
                reader.take(4);
                let deviation = reader.f32();
                reader.f32s(4);
                reader.path();
                reader.path();
                Op::Shadow(deviation)
            }
            16 => {
                let index = reader.count();
                reader.f32s(8);
                let step = [reader.f32(), reader.f32()];
                reader.f32s(4);
                Op::Tiles(index, step)
            }
            code => panic!("unknown operation {code}"),
        };
        match op {
            Op::Push => depth += 1,
            Op::Pop => depth = depth.checked_sub(1).expect("a matching push"),
            _ => {}
        }
        ops.push(op);
    }
    assert_eq!(depth, 0, "every push has its pop");
    ops
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> &'a [u8] {
        let (head, rest) = self.0.split_at(length);
        self.0 = rest;
        head
    }

    fn array<const N: usize>(&mut self) -> [u8; N] {
        self.take(N).try_into().expect("the length")
    }

    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }

    fn f32(&mut self) -> f32 {
        let value = f32::from_le_bytes(self.array());
        assert!(value.is_finite());
        value
    }

    fn f32s(&mut self, count: usize) {
        for _ in 0..count {
            self.f32();
        }
    }

    fn count(&mut self) -> usize {
        let mut value = 0;
        for shift in (0..).step_by(7) {
            let byte = self.u8();
            value |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
        }
        value
    }

    fn block(&mut self) -> &'a [u8] {
        let length = self.count();
        self.take(length)
    }

    fn string(&mut self) -> String {
        String::from_utf8(self.block().to_vec()).expect("UTF-8")
    }

    fn list<T>(&mut self, read: impl Fn(&mut Self) -> T) -> Vec<T> {
        (0..self.count()).map(|_| read(self)).collect()
    }

    fn path(&mut self) {
        for _ in 0..self.count() {
            let points = [1, 1, 2, 3, 0][usize::from(self.u8())];
            self.f32s(2 * points);
        }
    }

    fn stroke_style(&mut self) {
        self.f32();
        self.take(2);
        self.f32();
        let dashes = self.count();
        if dashes > 0 {
            self.f32s(dashes + 1);
        }
    }

    fn glyphs(&mut self) -> Op {
        self.count();
        let flags = self.u8();
        self.f32s(if flags & 4 == 0 { 2 } else { 3 });
        let area = (flags & 8 != 0).then(|| std::array::from_fn(|_| self.f32()));
        self.take(4);
        let text = self.string();
        let ids = self.list(|reader| {
            let id = reader.count();
            reader.count();
            if flags & 1 != 0 {
                reader.count();
            }
            u32::try_from(id).expect("a glyph ID")
        });
        self.count();
        Op::Glyphs { text, ids, area }
    }
}
