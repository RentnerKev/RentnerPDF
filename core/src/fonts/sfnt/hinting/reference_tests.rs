//! Random instruction programs move the points of a glyph as skrifa's interpreter moves them.

#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::unwrap_used,
    reason = "test code asserts invariants"
)]

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, Target};

use super::super::tests::Random;
use super::super::{FontRef, GlyphId};
use super::{Hinting, signatures};

const POINTS: usize = 9;
const CVT: usize = 6;
/// The PDF interpreter draws fonts with 1000 pixels per em. A font with as many units keeps
/// exact coordinates at that size. For others, skrifa measures some original distances in font
/// units and the results differ by the rounding of the scaled points.
const UNITS_PER_EM: u16 = 1000;
const PPEM: f32 = 1000.0;

/// The commands of an outline with coordinates in 1/64 pixels.
#[derive(Clone, Debug, Default, PartialEq)]
struct Commands(Vec<(char, Vec<f32>)>);

macro_rules! record {
    ($($pen:path),+) => {$(
        impl $pen for Commands {
            fn move_to(&mut self, x: f32, y: f32) {
                self.0.push(('M', vec![x * 64.0, y * 64.0]));
            }

            fn line_to(&mut self, x: f32, y: f32) {
                self.0.push(('L', vec![x * 64.0, y * 64.0]));
            }

            fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
                self.0.push(('Q', [cx0, cy0, x, y].map(|value| value * 64.0).to_vec()));
            }

            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
                panic!("a TrueType outline has no cubic curves");
            }

            fn close(&mut self) {
                self.0.push(('Z', Vec::new()));
            }
        }
    )+};
}

record!(crate::fonts::pen::OutlinePen, skrifa::outline::OutlinePen);

impl Commands {
    /// Whether both are the same up to `tolerance` and a share of each coordinate.
    fn matches(&self, other: &Self, tolerance: f32, share: f32) -> bool {
        let kinds = |commands: &Self| commands.0.iter().map(|it| it.0).collect::<Vec<_>>();
        let values = |commands: &Self| -> Vec<f32> {
            commands.0.iter().flat_map(|it| it.1.clone()).collect()
        };
        kinds(self) == kinds(other)
            && values(self)
                .into_iter()
                .zip(values(other))
                .all(|(a, b)| (a - b).abs() <= tolerance + share * b.abs())
    }
}

/// A font with an empty glyph 0 and a glyph 1 of two contours with nine points.
#[derive(Clone, Default)]
struct Font {
    points: Vec<(i16, i16)>,
    cvt: Vec<i16>,
    font_program: Vec<u8>,
    size_program: Vec<u8>,
    glyph_program: Vec<u8>,
    family: &'static str,
}

impl Font {
    /// No two points have the same x or y coordinate, so that every distance has a direction.
    fn random(random: &mut Random) -> Self {
        let mut axis = || -> Vec<i16> {
            let mut steps: Vec<i16> = (0..POINTS as i16).collect();
            for index in (1..POINTS).rev() {
                steps.swap(index, random.below(index + 1));
            }
            steps
                .iter()
                .map(|step| step * 7 - 15 + random.below(6) as i16)
                .collect()
        };
        let points = axis().into_iter().zip(axis()).collect();
        Self {
            points,
            cvt: (0..CVT).map(|_| random.below(40) as i16 - 10).collect(),
            ..Self::default()
        }
    }

    fn build(&self) -> Vec<u8> {
        let words = |values: &[u16]| -> Vec<u8> {
            values
                .iter()
                .flat_map(|value| value.to_be_bytes())
                .collect()
        };
        let mut head = vec![0; 54];
        head[..4].copy_from_slice(&[0, 1, 0, 0]);
        head[12..16].copy_from_slice(&0x5F0F_3CF5_u32.to_be_bytes());
        head[18..20].copy_from_slice(&UNITS_PER_EM.to_be_bytes());
        let mut hhea = vec![0; 36];
        hhea[..4].copy_from_slice(&[0, 1, 0, 0]);
        hhea[34..].copy_from_slice(&[0, 2]);
        // Version, glyphs, points, contours, composites, zones, twilight points, storage,
        // functions, instructions, stack, size of instructions, components and their depth.
        let maxp = words(&[1, 0, 2, 9, 2, 0, 0, 2, 12, 8, 16, 4, 256, 4000, 0, 0]);

        let mut glyph = words(&[2, 0, 0, 0, 0, 3, POINTS as u16 - 1]);
        glyph.extend(words(&[self.glyph_program.len() as u16]));
        glyph.extend(&self.glyph_program);
        // The third and the last two points are not on the curve.
        glyph.extend((0..POINTS).map(|index| u8::from(![2, 7, 8].contains(&index))));
        for axis in [|point: &(i16, i16)| point.0, |point: &(i16, i16)| point.1] {
            let mut last = 0;
            for value in self.points.iter().map(axis) {
                glyph.extend((value - last).to_be_bytes());
                last = value;
            }
        }
        glyph.resize(glyph.len().next_multiple_of(4), 0);
        let loca = words(&[0, 0, glyph.len() as u16 / 2]);
        // A name record for the family in US English.
        let family: Vec<u16> = self.family.encode_utf16().collect();
        let mut name = words(&[0, 1, 18, 3, 1, 0x409, 1, family.len() as u16 * 2, 0]);
        name.extend(words(&family));

        sfnt(&[
            (
                b"cvt ",
                words(
                    &self
                        .cvt
                        .iter()
                        .map(|value| *value as u16)
                        .collect::<Vec<_>>(),
                ),
            ),
            (b"fpgm", self.font_program.clone()),
            (b"glyf", glyph),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", words(&[900, 0, 900, 30])),
            (b"loca", loca),
            (b"maxp", maxp),
            (b"name", name),
            (b"prep", self.size_program.clone()),
        ])
    }

    /// The glyph as both interpreters draw it.
    fn draw(&self) -> (Commands, Commands) {
        let data = self.build();
        let font = FontRef::new(&data).expect("a font");
        let hinting = Hinting::prepare(&font, PPEM).expect("prepared instructions");
        let outline = font.glyf_outlines().unwrap().get(GlyphId::new(1)).unwrap();
        let mut drawn = Commands::default();
        let result = outline.draw_hinted(&hinting, &mut drawn);
        assert_eq!(result, Ok(()), "{:02X?}", self.glyph_program);

        let font = skrifa::FontRef::new(&data).expect("a font");
        let outlines = font.outline_glyphs();
        let options = HintingOptions {
            engine: Engine::Interpreter,
            target: Target::Mono,
        };
        let size = Size::new(PPEM);
        let instance =
            HintingInstance::new(&outlines, size, LocationRef::default(), options).unwrap();
        let mut expected = Commands::default();
        outlines
            .get(skrifa::GlyphId::new(1))
            .unwrap()
            .draw(DrawSettings::hinted(&instance, false), &mut expected)
            .unwrap();
        (drawn, expected)
    }
}

fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut data = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
    let mut offset = 12 + 16 * tables.len();
    for (tag, table) in tables {
        data.extend_from_slice(*tag);
        data.extend([0; 4]);
        data.extend((offset as u32).to_be_bytes());
        data.extend((table.len() as u32).to_be_bytes());
        offset += table.len().next_multiple_of(4);
    }
    for (_, table) in tables {
        data.extend(table);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    data
}

/// What an instruction takes from the stack.
#[derive(Clone, Copy)]
enum Operand {
    Point,
    /// A distance in 1/64 pixels, or any number.
    Number,
    Positive,
    Cvt,
    Storage,
    /// The index of a contour, or the zone of the glyph.
    Contour,
    Glyph,
    /// The base and shift of exceptions by size, and a byte for a rounding mode.
    Base,
    Shift,
    Byte,
}
use Operand::{Base, Byte, Contour, Cvt, Glyph, Number, Point, Positive, Shift, Storage};

/// Instructions without a result, as a range of opcodes with the operands in push order.
const ACTIONS: &[(u8, u8, &[Operand])] = &[
    (0x10, 0x12, &[Point]),
    (0x18, 0x19, &[]),
    (0x1A, 0x1A, &[Positive]),
    (0x1D, 0x1E, &[Positive]),
    (0x1F, 0x1F, &[Number]),
    (0x27, 0x27, &[Point, Point]),
    (0x29, 0x29, &[Point]),
    (0x2E, 0x2F, &[Point]),
    (0x30, 0x31, &[]),
    (0x34, 0x35, &[Contour]),
    (0x36, 0x37, &[Glyph]),
    (0x3A, 0x3B, &[Point, Number]),
    (0x3D, 0x3D, &[]),
    (0x3E, 0x3F, &[Point, Cvt]),
    (0x42, 0x42, &[Storage, Number]),
    (0x44, 0x44, &[Cvt, Number]),
    (0x48, 0x48, &[Point, Number]),
    (0x4D, 0x4E, &[]),
    (0x5E, 0x5E, &[Base]),
    (0x5F, 0x5F, &[Shift]),
    (0x70, 0x70, &[Cvt, Number]),
    (0x76, 0x76, &[Byte]),
    (0x7A, 0x7A, &[]),
    (0x7C, 0x7D, &[]),
    (0xE0, 0xFF, &[Point, Cvt]),
];

/// Instructions that leave one number.
const VALUES: &[(u8, u8, &[Operand])] = &[
    (0x43, 0x43, &[Storage]),
    (0x45, 0x45, &[Cvt]),
    (0x46, 0x47, &[Point]),
    (0x49, 0x49, &[Point, Point]),
    (0x4B, 0x4B, &[]),
    (0x50, 0x55, &[Number, Number]),
    (0x56, 0x57, &[Number]),
    (0x5A, 0x5B, &[Number, Number]),
    (0x5C, 0x5C, &[Number]),
    (0x60, 0x61, &[Number, Number]),
    (0x62, 0x62, &[Number, Positive]),
    (0x63, 0x63, &[Number, Number]),
    (0x64, 0x6B, &[Number]),
    (0x8B, 0x8C, &[Number, Number]),
];

/// Writes random instructions that are valid for [`Font`].
struct Programmer<'a> {
    random: &'a mut Random,
    program: Vec<u8>,
    /// The ends of the steps of the program, which work without each other.
    steps: Vec<usize>,
}

impl Programmer<'_> {
    fn push(&mut self, value: i32) {
        match u8::try_from(value) {
            Ok(value) => self.program.extend([0xB0, value]),
            Err(_) => {
                self.program.push(0xB8);
                self.program.extend((value as i16).to_be_bytes());
            }
        }
    }

    fn push_operand(&mut self, operand: Operand) {
        let mut below = |bound: usize| self.random.below(bound) as i32;
        let value = match operand {
            Point => below(POINTS),
            Number => below(400) - 200,
            Positive => below(120) + 1,
            Cvt => below(CVT),
            Storage => below(8),
            Contour => below(2),
            Glyph => 1,
            Base => PPEM as i32 - 4 + below(6),
            Shift => below(7),
            Byte => below(256),
        };
        self.push(value);
    }

    fn pick(&mut self, choices: &[(u8, u8, &[Operand])]) {
        let (first, last, operands) = choices[self.random.below(choices.len())];
        for operand in operands {
            self.push_operand(*operand);
        }
        let opcode = first + self.random.below(usize::from(last - first) + 1) as u8;
        self.program.push(opcode);
    }

    /// Axes, or lines between points and free vectors if `diagonal`.
    fn vectors(&mut self, diagonal: bool) {
        if diagonal && self.random.below(2) == 0 {
            self.pick(&[
                (0x06, 0x09, &[Point, Point]),
                (0x0A, 0x0B, &[Number, Number]),
                (0x0E, 0x0E, &[]),
                (0x86, 0x87, &[Point, Point]),
            ]);
        } else {
            self.pick(&[(0x00, 0x05, &[])]);
        }
    }

    /// SRP1 and SRP2 with two points. Between equal ones, skrifa interpolates in font units.
    fn interpolation_range(&mut self) {
        let first = self.random.below(POINTS);
        let second = (first + 1 + self.random.below(POINTS - 1)) % POINTS;
        for (point, opcode) in [(first, 0x11), (second, 0x12)] {
            self.push(point as i32);
            self.program.push(opcode);
        }
    }

    /// An instruction for several points: SHP, SHPIX, IP, ALIGNRP or FLIPPT.
    fn repeated(&mut self) {
        let count = self.random.below(4) + 1;
        for _ in 0..count {
            self.push_operand(Point);
        }
        self.push(count as i32);
        self.program.push(0x17);
        self.pick(&[
            (0x32, 0x33, &[]),
            (0x38, 0x38, &[Number]),
            (0x3C, 0x3C, &[]),
            (0x80, 0x80, &[]),
        ]);
    }

    /// Distances between the original points, for IP, MDRP and MD. skrifa measures them in whole
    /// font units, which are coarse along a diagonal.
    fn original_distances(&mut self) {
        match self.random.below(3) {
            0 => {
                self.interpolation_range();
                self.pick(&[(0x39, 0x39, &[Point])]);
            }
            1 => self.pick(&[(0xC0, 0xDF, &[Point])]),
            _ => {
                self.push_operand(Point);
                self.pick(&[(0x4A, 0x4A, &[Point, Point])]);
                self.program.push(0x48);
            }
        }
    }

    /// Exceptions of points or control values for sizes near that of the font.
    fn exceptions(&mut self) {
        let is_cvt = self.random.below(2) == 0;
        let count = self.random.below(4);
        for _ in 0..count {
            self.push_operand(Byte);
            self.push_operand(if is_cvt { Cvt } else { Point });
        }
        self.push(count as i32);
        let opcodes = if is_cvt {
            [0x73, 0x74, 0x75]
        } else {
            [0x5D, 0x71, 0x72]
        };
        let opcode = opcodes[self.random.below(3)];
        self.program.push(opcode);
    }

    /// A computation whose result becomes the coordinate of a point.
    fn computation(&mut self) {
        self.push_operand(Point);
        self.pick(VALUES);
        self.program.push(0x48);
    }

    fn finish(self) -> Vec<Vec<u8>> {
        let starts = std::iter::once(0).chain(self.steps.iter().copied());
        let steps = starts.zip(&self.steps);
        steps
            .map(|(start, end)| self.program[start..*end].to_vec())
            .collect()
    }

    fn glyph(mut self, diagonal: bool) -> Vec<Vec<u8>> {
        for _ in 0..self.random.below(24) + 1 {
            match self.random.below(14) {
                0 | 1 => self.vectors(diagonal),
                2 | 3 => self.repeated(),
                4 => self.exceptions(),
                5 | 6 => self.computation(),
                7 => {
                    // FLIPRGON and FLIPRGOFF, from the lower to the upper point.
                    let low = self.random.below(POINTS);
                    let high = low + self.random.below(POINTS - low);
                    self.push(low as i32);
                    self.push(high as i32);
                    self.pick(&[(0x81, 0x82, &[])]);
                }
                8 | 9 if !diagonal => self.original_distances(),
                _ => self.pick(ACTIONS),
            }
            self.steps.push(self.program.len());
        }
        self.finish()
    }

    /// Instructions with points of the twilight zone, which exist as soon as they are placed.
    fn twilight(mut self) -> Vec<Vec<u8>> {
        self.push(0);
        self.program.push(0x16);
        for point in 0..POINTS {
            self.push(point as i32);
            self.push_operand(Cvt);
            let round = self.random.below(2) as u8;
            self.program.extend([0x3E + round, round]);
        }
        self.steps.push(self.program.len());
        for _ in 0..self.random.below(16) + 4 {
            match self.random.below(7) {
                0 => {
                    let zone = self.random.below(2) as i32;
                    self.push(zone);
                    self.pick(&[(0x13, 0x15, &[])]);
                }
                1 => self.vectors(false),
                2 => {
                    self.interpolation_range();
                    self.pick(&[(0x39, 0x39, &[Point])]);
                }
                // skrifa places twilight points at a quarter of the distance for MSIRP and MIRP,
                // where the specification uses all of it.
                3 => {
                    self.program.extend([0xB0, 1, 0x14]);
                    self.pick(&[(0x3A, 0x3B, &[Point, Number]), (0xE0, 0xFF, &[Point, Cvt])]);
                }
                _ => self.pick(&[
                    (0x10, 0x12, &[Point]),
                    (0x2E, 0x2F, &[Point]),
                    (0x32, 0x33, &[Point]),
                    (0x3C, 0x3C, &[Point]),
                    (0x3E, 0x3F, &[Point, Cvt]),
                    (0x48, 0x48, &[Point, Number]),
                    (0xC0, 0xDF, &[Point]),
                ]),
            }
            self.steps.push(self.program.len());
        }
        self.finish()
    }
}

/// Draw fonts with random programs, and compare them with a tolerance in 1/64 pixels and as a
/// share of each coordinate.
fn compare(
    count: u64,
    (tolerance, share): (f32, f32),
    write: impl Fn(Programmer<'_>) -> Vec<Vec<u8>>,
) {
    let mut unhinted = 0;
    let mut differences = Vec::new();
    for seed in 1..=count {
        let mut random = Random(seed * 0x9E37_79B9);
        let mut font = Font::random(&mut random);
        let plain = font.draw().0;
        let mut steps = write(Programmer {
            random: &mut random,
            program: Vec::new(),
            steps: Vec::new(),
        });
        let mut differs = |steps: &[Vec<u8>]| {
            font.glyph_program = steps.concat();
            let (drawn, expected) = font.draw();
            unhinted += u64::from(drawn == plain);
            let matches = drawn.matches(&expected, tolerance, share);
            (!matches).then(|| format!("{drawn:?}\n{expected:?}"))
        };
        let Some(mut report) = differs(&steps) else {
            continue;
        };
        // Leave out all steps without which the program still differs.
        for index in (0..steps.len()).rev() {
            let step = steps.remove(index);
            match differs(&steps) {
                Some(shorter) => report = shorter,
                None => steps.insert(index, step),
            }
        }
        differences.push(format!("{seed}: {steps:02X?}\n{report}"));
    }
    differences.sort_by_key(String::len);
    assert!(
        differences.is_empty(),
        "{} of {count} differ\n{}",
        differences.len(),
        differences[..differences.len().min(12)].join("\n")
    );
    assert!(unhinted < count / 4, "{unhinted} programs moved nothing");
}

#[test]
fn programs_along_the_axes_move_points_like_skrifa() {
    compare(4000, (1.0, 0.0), |programmer| programmer.glyph(false));
}

#[test]
fn programs_along_diagonals_move_points_like_skrifa() {
    // skrifa normalizes vectors with integers. The difference grows where the direction in
    // which points move is almost perpendicular to that of the distances.
    compare(4000, (8.0, 0.005), |programmer| programmer.glyph(true));
}

#[test]
fn programs_with_twilight_points_move_points_like_skrifa() {
    compare(4000, (0.0, 0.0), |programmer| programmer.twilight());
}

#[test]
fn fonts_that_need_their_instructions_are_known_by_name_or_tables() {
    let needs = |font: &Font| {
        let data = font.build();
        signatures::requires_instructions(&FontRef::new(&data).expect("a font"))
    };
    let mut font = Font::random(&mut Random(7));
    assert!(!needs(&font));
    font.family = "ABCDEF+MingLiU";
    assert!(needs(&font));
    font.family = "Another MingLiU of 26 letters";
    assert!(!needs(&font));

    // Tables with a known length and sum.
    font.family = "";
    let table = |sum: u32, length: usize| {
        let mut table = vec![0; length];
        table[..4].copy_from_slice(&sum.to_be_bytes());
        table
    };
    font.cvt = vec![0xFFFB_u16 as i16, 0xFFFC_u16 as i16, 0, 0];
    font.font_program = table(0x9C9E_48B8, 0xBEA2);
    font.size_program = table(0x7002_0112, 8);
    assert!(needs(&font));
    font.size_program[7] = 1;
    assert!(!needs(&font));
}

/// Programs of the stack, of functions and of branches. Each one moves a point to its result.
#[test]
fn control_flow_and_functions_work_like_in_skrifa() {
    let mut font = Font::random(&mut Random(99));
    font.font_program = [
        // Function 0 doubles a number, function 1 adds 70 and calls function 0 if it is over 100.
        &[0xB0, 0, 0x2C, 0x20, 0x60, 0x2D][..],
        &[0xB0, 1, 0x2C, 0xB0, 70, 0x60, 0x20, 0xB0, 100, 0x52, 0x58],
        &[0xB0, 0, 0x2B, 0x59, 0x2D],
        // Instruction 0xA0 negates a number.
        &[0xB0, 0xA0, 0x89, 0x65, 0x2D],
    ]
    .concat();
    // A control value in font units and storage for all glyphs. Axes, reference points and the
    // rounding mode are only those of the size program.
    font.size_program = vec![
        0xB1, 2, 33, 0x70, 0xB1, 5, 77, 0x42, 0x19, 0x00, 0xB0, 4, 0x10, 0xB0, 3, 0x17,
    ];
    let programs: &[&[u8]] = &[
        // DUP and ADD, SWAP and SUB, CINDEX, MINDEX, ROLL, DEPTH, CLEAR.
        &[0xB1, 1, 90, 0x20, 0x60, 0x48],
        &[0xB2, 1, 90, 200, 0x23, 0x61, 0x48],
        &[0x40, 5, 1, 90, 50, 20, 3, 0x25, 0x61, 0x61, 0x61, 0x48],
        &[0x40, 5, 1, 90, 50, 20, 3, 0x26, 0x61, 0x61, 0x48],
        &[0xB3, 1, 90, 50, 20, 0x8A, 0x61, 0x61, 0x48],
        &[
            0xB2, 4, 4, 4, 0x22, 0xB0, 1, 0x24, 0x24, 0x60, 0x21, 0xB0, 99, 0x48,
        ],
        // Words, one and many.
        &[0xB9, 0, 1, 0xFE, 0x00, 0x48],
        &[0x41, 2, 0, 1, 2, 0, 0x48],
        // CALL and LOOPCALL, and the new instruction.
        &[0xB2, 1, 10, 1, 0x2B, 0x48],
        &[0xB2, 1, 60, 1, 0x2B, 0x48],
        &[0xB3, 1, 10, 4, 0, 0x2A, 0x48],
        &[0xB1, 1, 120, 0xA0, 0x48],
        // The values of the size program.
        &[0xB1, 1, 2, 0x45, 0x48],
        &[0xB1, 1, 5, 0x43, 0x48],
        &[0xB1, 1, 100, 0x68, 0x48],
        // IF with and without ELSE, and nested ones that are left out.
        &[0xB1, 1, 1, 0x58, 0xB0, 10, 0x1B, 0xB0, 200, 0x59, 0x48],
        &[
            0xB1, 1, 0, 0x58, 0xB0, 1, 0x58, 0x59, 0x1B, 0xB0, 200, 0x59, 0x48,
        ],
        &[0xB2, 1, 50, 0, 0x58, 0x21, 0x41, 1, 0x59, 0x59, 0x59, 0x48],
        // JMPR, JROT and JROF, taken or not.
        &[0xB2, 1, 50, 4, 0x1C, 0xB0, 9, 0x60, 0x48],
        &[0xB3, 1, 50, 4, 1, 0x78, 0xB0, 9, 0x60, 0x48],
        &[0xB3, 1, 50, 4, 0, 0x78, 0xB0, 9, 0x60, 0x48],
        &[0xB3, 1, 50, 4, 0, 0x79, 0xB0, 9, 0x60, 0x48],
        &[0xB3, 1, 50, 4, 1, 0x79, 0xB0, 9, 0x60, 0x48],
        // Both vectors, the freedom vector from the other one, and instructions without effect.
        &[0xB0, 1, 0x0C, 0x61, 0x48],
        &[0x02, 0x0E, 0xB0, 1, 0x0D, 0x61, 0x48],
        &[
            0xB1, 1, 70, 0x6C, 0x7E, 0xB0, 70, 0x7F, 0xB0, 70, 0x85, 0xB0, 1, 0xB0, 70, 0x48,
        ],
        // Single widths replace distances near them.
        &[
            0xB0, 30, 0x1F, 0xB8, 0x7F, 0xFF, 0x1E, 0xB0, 3, 0xC0, 0xB1, 4, 3, 0xE0,
        ],
        // The numbers of sizes and of glyph properties.
        &[0xB0, 1, 0x4B, 0x48],
        &[0xB1, 1, 0x0A, 0x88, 0x48],
    ];
    for program in programs {
        font.glyph_program = program.to_vec();
        let (drawn, expected) = font.draw();
        assert_eq!(drawn, expected, "{program:02X?}");
    }

    // The size program can turn off the programs of glyphs, or its own settings for them,
    // here the minimum distance.
    font.glyph_program = vec![0xB1, 1, 90, 0x48, 0xB0, 0, 0xC8];
    font.size_program = vec![0xB9, 0x20, 0, 0, 0, 0x21, 0x1A];
    let with_settings = font.draw();
    font.size_program.extend([0xB1, 2, 2, 0x8E]);
    let without_settings = font.draw();
    font.size_program = vec![0xB1, 1, 1, 0x8E];
    let without_programs = font.draw();
    font.size_program = vec![0xB1, 1, 1, 0x8E, 0xB1, 0, 1, 0x8E];
    let with_programs = font.draw();
    for (drawn, expected) in [
        &with_settings,
        &without_settings,
        &without_programs,
        &with_programs,
    ] {
        assert_eq!(drawn, expected);
    }
    assert_ne!(with_settings, without_settings);
    assert_ne!(without_settings, without_programs);
    assert_eq!(without_settings, with_programs);
}

#[test]
fn invalid_programs_stop_with_an_error() {
    use super::HintError::{self, InvalidProgram, Limit, UnknownInstruction};

    let mut font = Font::random(&mut Random(5));
    let run = |font: &Font| -> Result<(), HintError> {
        let data = font.build();
        let font = FontRef::new(&data).expect("a font");
        let hinting = Hinting::prepare(&font, PPEM)?;
        let outline = font.glyf_outlines().unwrap().get(GlyphId::new(1)).unwrap();
        outline
            .draw_hinted(&hinting, &mut Commands::default())
            .map_err(|error| match error {
                super::super::outline::DrawError::Hinting(error) => error,
                other => panic!("{other}"),
            })
    };
    assert_eq!(run(&font), Ok(()));
    let programs: &[(&[u8], HintError)] = &[
        // An empty stack, a negative index, and points, values and contours that do not exist.
        (&[0x21], InvalidProgram),
        (&[0x6C], InvalidProgram),
        (&[0x8A], InvalidProgram),
        (&[0xB8, 0xFF, 0xFF, 0x2E], InvalidProgram),
        (&[0xB0, 200, 0x2E], InvalidProgram),
        (&[0xB1, 1, 200, 0x3E], InvalidProgram),
        (&[0xB1, 1, 200, 0xE0], InvalidProgram),
        (&[0xB1, 1, 200, 0x45, 0x48], InvalidProgram),
        (&[0xB1, 200, 1, 0x42], InvalidProgram),
        (&[0xB0, 5, 0x34], InvalidProgram),
        (&[0xB0, 2, 0x36], InvalidProgram),
        (&[0xB0, 2, 0x13], InvalidProgram),
        (&[0xB0, 200, 0x80], InvalidProgram),
        (&[0xB1, 5, 2, 0x81], InvalidProgram),
        (&[0xB0, 0, 0x16, 0xB0, 1, 0x34], InvalidProgram),
        // Operands, branches, jumps and definitions that end too late.
        (&[0xB1, 1], InvalidProgram),
        (&[0x40], InvalidProgram),
        (&[0xB8, 1], InvalidProgram),
        (&[0xB0, 0, 0x58], InvalidProgram),
        (&[0xB0, 0, 0x58, 0xB7, 1], InvalidProgram),
        (&[0xB0, 99, 0x1C], InvalidProgram),
        (&[0xB0, 9, 0x2C, 0x20], InvalidProgram),
        (&[0xB0, 9, 0x2C, 0xB0, 9, 0x2C, 0x2D], InvalidProgram),
        (&[0x2D], InvalidProgram),
        // Division by zero, a shift over six, a function that does not exist.
        (&[0xB1, 1, 0, 0x62], InvalidProgram),
        (&[0xB0, 7, 0x5F], InvalidProgram),
        (&[0xB0, 9, 0x2B], InvalidProgram),
        (&[0xB0, 9, 0x25], InvalidProgram),
        // A function that calls itself, too many values, too many rounds.
        (&[0xB0, 9, 0x2C, 0xB0, 9, 0x2B, 0x2D, 0xB0, 9, 0x2B], Limit),
        (&[0xB0, 1, 0x20, 0xB8, 0xFF, 0xFC, 0x1C], Limit),
        (&[0xB8, 0x7F, 0xFF, 0x20, 0x63, 0x17, 0xB0, 1, 0x32], Limit),
        (&[0xA5], UnknownInstruction(0xA5)),
        (&[0x91], UnknownInstruction(0x91)),
    ];
    for (program, error) in programs {
        font.glyph_program = program.to_vec();
        assert_eq!(run(&font), Err(*error), "{program:02X?}");
    }
    // The programs of the font and of the size can fail as well.
    font.glyph_program.clear();
    font.font_program = vec![0x21];
    assert_eq!(run(&font), Err(InvalidProgram));
    font.font_program.clear();
    font.size_program = vec![0xA5];
    let error = run(&font).expect_err("an unknown instruction");
    assert_eq!(error.to_string(), "unknown TrueType instruction 0xa5");
    assert!(!InvalidProgram.to_string().is_empty() && !Limit.to_string().is_empty());

    // Sizes that the interpreter cannot express.
    font.size_program.clear();
    let data = font.build();
    let font = FontRef::new(&data).expect("a font");
    for ppem in [0.0, -1.0, 40000.0, f32::NAN] {
        assert!(Hinting::prepare(&font, ppem).is_err(), "{ppem}");
    }
}
