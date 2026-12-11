//! Differential tests of the ICC engine against moxcms 0.8.1, which converted ICC colours
//! before, created with the options and fallbacks of the former implementation.
//!
//! The former options let moxcms interpolate 8-bit LUT transforms in Q0.15 fixed point on
//! nodes rounded to 8 bits, which alone deviates from the exact result by up to about
//! 3 levels. The `float` rows compare `convert` with moxcms' floating-point path as well,
//! which isolates differences of the engines themselves.
//!
//! `corpus_profiles_match_moxcms` compares every ICC profile embedded in the PDFs, and
//! every `.icc`/`.icm` file, of the directories in `RENTNERPDF_ICC_CORPUS` (separated by
//! `;`) and is skipped without it. Run it with `--nocapture` to see the report.

use super::colorimetry::srgb_encode;
use super::curve::tests::{curv, para};
use super::grid::Grid;
use super::lut::tests::{lut8, lut16};
use super::profile::tests::build_profile;
use super::profile::{DataColorSpace, DeviceToPcs, Profile};
use super::{ICCProfile, LabTransform};
use crate::color::{ToLuma, ToRgb};
use crate::syntax::object::Object;
use crate::syntax::object::dict::keys::N;
use crate::syntax::pdf::Pdf;
use moxcms::{
    ColorProfile, InPlaceTransformExecutor, Layout, Transform8BitExecutor, TransformOptions,
};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

type InPlaceExecutor = Arc<dyn InPlaceTransformExecutor<u8> + Send + Sync>;

const PATHS: [&str; 4] = ["convert", "float", "images", "luma"];

const CGATS: &[u8] = include_bytes!("../../../assets/CGATS001Compat-v2-micro.icc");
const SRGB_V2: &[u8] = include_bytes!("../../../../rentnerpdf-pdf/icc/sRGB-v2-magic.icc");
const SRGB_V4: &[u8] = include_bytes!("../../../../rentnerpdf-pdf/icc/sRGB-v4.icc");
const GREY_V2: &[u8] = include_bytes!("../../../../rentnerpdf-pdf/icc/sGrey-v2-magic.icc");
const GREY_V4: &[u8] = include_bytes!("../../../../rentnerpdf-pdf/icc/sGrey-v4.icc");

/// The moxcms transforms of the former `ICCProfile`, which failed where these fail, plus
/// `convert` in floating point.
struct Oracle {
    convert: Option<Arc<Transform8BitExecutor>>,
    convert_float: Option<Arc<Transform8BitExecutor>>,
    in_place: Option<InPlaceExecutor>,
    luma: Option<InPlaceExecutor>,
}

impl Oracle {
    fn new(data: &[u8], channels: usize) -> Option<Self> {
        Self::from_profile(ColorProfile::new_from_slice(data).ok()?, channels)
    }

    fn from_profile(source: ColorProfile, channels: usize) -> Option<Self> {
        let layout = match channels {
            1 => Layout::Gray,
            3 => Layout::Rgb,
            4 => Layout::Rgba,
            _ => return None,
        };
        let options = TransformOptions::default();
        let srgb = ColorProfile::new_srgb();
        let luma = (layout == Layout::Gray)
            .then(|| {
                let mut gray = ColorProfile::new_gray_with_gamma(1.0);
                gray.gray_trc = srgb.red_trc.clone();
                source
                    .create_in_place_transform_8bit(layout, &gray, options)
                    .ok()
            })
            .flatten();
        let in_place = (layout == Layout::Rgb)
            .then(|| {
                source
                    .create_in_place_transform_8bit(layout, &srgb, options)
                    .ok()
            })
            .flatten();
        let convert = source.create_transform_8bit(layout, &srgb, Layout::Rgb, options);
        // Without an in-place transform the former constructor failed with `convert`.
        let convert = match in_place {
            Some(_) => convert.ok(),
            None => Some(convert.ok()?),
        };
        let float = TransformOptions {
            prefer_fixed_point: false,
            ..options
        };
        let convert_float = source
            .create_transform_8bit(layout, &srgb, Layout::Rgb, float)
            .ok();
        Some(Self {
            convert,
            convert_float,
            in_place,
            luma,
        })
    }
}

/// Differences of one comparison.
#[derive(Debug, Default, Clone)]
struct Stats {
    profiles: usize,
    samples: usize,
    max: [u8; 3],
    above_one: usize,
}

impl Stats {
    /// Compares pixels of `channels` values (1 or 3) and returns the largest difference
    /// with the input of the pixel it occurred at.
    fn add(&mut self, input: &[u8], ours: &[u8], theirs: &[u8], channels: usize) -> Worst {
        let input_channels = input.len() / (ours.len() / channels);
        let mut worst = Worst::default();
        self.profiles += 1;
        for (index, (ours, theirs)) in ours
            .chunks_exact(channels)
            .zip(theirs.chunks_exact(channels))
            .enumerate()
        {
            self.samples += 1;
            let mut pixel_max = 0;
            for (channel, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                let diff = ours.abs_diff(*theirs);
                self.max[channel] = self.max[channel].max(diff);
                pixel_max = pixel_max.max(diff);
            }
            if pixel_max > 1 {
                self.above_one += 1;
            }
            if pixel_max > worst.diff {
                worst = Worst {
                    diff: pixel_max,
                    input: input[index * input_channels..(index + 1) * input_channels].to_vec(),
                    ours: ours.to_vec(),
                    theirs: theirs.to_vec(),
                };
            }
        }
        worst
    }

    fn merge(&mut self, other: &Self) {
        self.profiles += other.profiles;
        self.samples += other.samples;
        for (max, other) in self.max.iter_mut().zip(other.max) {
            *max = (*max).max(other);
        }
        self.above_one += other.above_one;
    }

    fn max_diff(&self) -> u8 {
        self.max.into_iter().max().unwrap_or(0)
    }
}

#[derive(Debug, Default, Clone)]
struct Worst {
    diff: u8,
    input: Vec<u8>,
    ours: Vec<u8>,
    theirs: Vec<u8>,
}

/// The comparisons of one profile, in the order of [`PATHS`].
#[derive(Debug, Default)]
struct Comparison([Option<(Stats, Worst)>; 4]);

impl Comparison {
    /// The largest difference against the former transforms, without the float rows.
    fn max_diff(&self) -> u8 {
        self.0
            .iter()
            .enumerate()
            .filter(|(index, _)| PATHS[*index] != "float")
            .filter_map(|(_, part)| part.as_ref())
            .map(|(stats, _)| stats.max_diff())
            .max()
            .unwrap_or(0)
    }

    fn path(&self, path: &str) -> Option<&Stats> {
        let index = PATHS.iter().position(|candidate| *candidate == path)?;
        self.0[index].as_ref().map(|(stats, _)| stats)
    }
}

fn compare_pixels(input: &[u8], ours: &[u8], theirs: &[u8], channels: usize) -> (Stats, Worst) {
    let mut stats = Stats::default();
    let worst = stats.add(input, ours, theirs, channels);
    (stats, worst)
}

fn levels(count: usize) -> Vec<u8> {
    (0..count)
        .map(|index| ((index * 255 + (count - 1) / 2) / (count - 1)) as u8)
        .collect()
}

/// All gray levels, 17³ three-channel and 9⁴ four-channel values.
fn samples(channels: usize) -> Vec<u8> {
    match channels {
        1 => (0..=255).collect(),
        _ => {
            let levels = levels(if channels == 3 { 17 } else { 9 });
            let mut samples = vec![Vec::new()];
            for _ in 0..channels {
                samples = samples
                    .into_iter()
                    .flat_map(|prefix| {
                        levels.iter().map(move |level| {
                            let mut sample = prefix.clone();
                            sample.push(*level);
                            sample
                        })
                    })
                    .collect();
            }
            samples.concat()
        }
    }
}

fn compare(ours: &ICCProfile, oracle: &Oracle, channels: usize) -> Comparison {
    let input = samples(channels);
    let pixels = input.len() / channels;
    let mut actual = vec![0; pixels * 3];
    let converted = ours.convert(&input, &mut actual).is_some();
    let convert_with = |transform: &Option<Arc<Transform8BitExecutor>>| {
        let mut theirs = vec![0; pixels * 3];
        let ok = transform.as_ref()?.transform(&input, &mut theirs).is_ok();
        (ok && converted).then(|| compare_pixels(&input, &actual, &theirs, 3))
    };
    let convert = convert_with(&oracle.convert);
    let float = convert_with(&oracle.convert_float);

    // Images: the former in-place transform, else `convert`.
    let images = (channels == 3)
        .then(|| {
            let mut theirs = input.clone();
            let theirs_ok = match (&oracle.in_place, &oracle.convert) {
                (Some(in_place), _) => in_place.transform(&mut theirs).is_ok(),
                (None, Some(convert)) => convert.transform(&input, &mut theirs).is_ok(),
                (None, None) => false,
            };
            let mut actual = input.clone();
            (theirs_ok && ours.convert_in_place(&mut actual).is_some())
                .then(|| compare_pixels(&input, &actual, &theirs, 3))
        })
        .flatten();

    let luma = oracle.luma.as_ref().and_then(|luma| {
        let mut theirs = input.clone();
        let mut actual = input.clone();
        (luma.transform(&mut theirs).is_ok() && ours.to_luma(&mut actual).is_some())
            .then(|| compare_pixels(&input, &actual, &theirs, 1))
    });
    Comparison([convert, float, images, luma])
}

/// The model the engine uses for a profile.
fn class(profile: &Profile) -> String {
    let space = match profile.color_space {
        DataColorSpace::Gray => "gray",
        DataColorSpace::Rgb => "RGB",
        DataColorSpace::Cmyk => "CMYK",
        DataColorSpace::Lab => "Lab",
        DataColorSpace::Other { .. } => "other",
    };
    let model = match profile.device_to_pcs {
        DeviceToPcs::GrayTrc(_) => "TRC",
        DeviceToPcs::MatrixShaper { .. } => "matrix/TRC",
        DeviceToPcs::Lut(_) => "AToB0",
    };
    format!("{space} {model}")
}

/// Header facts for the report: version, PCS, `AToB0` type and device model.
fn describe(data: &[u8]) -> String {
    let text = |range: std::ops::Range<usize>| {
        data.get(range)
            .map(|bytes| {
                String::from_utf8_lossy(bytes)
                    .trim_end_matches('\0')
                    .to_string()
            })
            .unwrap_or_default()
    };
    let count = data.get(128..132).map_or(0, |bytes| {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }) as usize;
    let a2b0 = (0..count.min(256))
        .map(|index| 132 + 12 * index)
        .find(|entry| data.get(*entry..entry + 4) == Some(b"A2B0".as_slice()))
        .and_then(|entry| {
            let offset = data.get(entry + 4..entry + 8)?;
            let offset = u32::from_be_bytes([offset[0], offset[1], offset[2], offset[3]]) as usize;
            Some(text(offset..offset + 4))
        })
        .unwrap_or_else(|| "-".to_string());
    format!(
        "v{}.{} class {} PCS {} A2B0 {} model '{}' {} bytes",
        data.get(8).copied().unwrap_or(0),
        data.get(9).copied().unwrap_or(0) >> 4,
        text(12..16),
        text(20..24),
        a2b0,
        text(52..56),
        data.len()
    )
}

#[derive(Default)]
struct Report {
    classes: BTreeMap<String, [Stats; 4]>,
    rejected_by_both: usize,
    only_ours: Vec<String>,
    only_theirs: Vec<String>,
    outliers: Vec<String>,
}

impl Report {
    fn add(&mut self, name: &str, data: &[u8], channels: usize) -> Option<Comparison> {
        let ours = ICCProfile::new(data, channels);
        let oracle = Oracle::new(data, channels);
        // `ICCProfile` drops its parsed profile once it converts.
        let class = Profile::parse(data)
            .map(|profile| class(&profile))
            .unwrap_or_default();
        let (ours, oracle) = match (ours, oracle) {
            (Some(ours), Some(oracle)) => (ours, oracle),
            (None, None) => {
                self.rejected_by_both += 1;
                return None;
            }
            (Some(_), None) => {
                self.only_ours
                    .push(format!("{name}: {class} ({})", describe(data)));
                return None;
            }
            (None, Some(_)) => {
                self.only_theirs.push(format!("{name}: {}", describe(data)));
                return None;
            }
        };

        let comparison = compare(&ours, &oracle, channels);
        let totals = self.classes.entry(class.clone()).or_default();
        for (total, part) in totals.iter_mut().zip(&comparison.0) {
            if let Some((part, _)) = part {
                total.merge(part);
            }
        }
        if comparison.max_diff() > 2 {
            let mut line = format!("{name}: {class} ({})", describe(data));
            for (label, part) in PATHS.iter().zip(&comparison.0) {
                if let Some((stats, worst)) = part {
                    line.push_str(&format!(
                        "\n    {label}: max {:?}, {:.2} % > 1, worst {:?} -> ours {:?}, moxcms {:?}",
                        stats.max,
                        percent(stats.above_one, stats.samples),
                        worst.input,
                        worst.ours,
                        worst.theirs
                    ));
                }
            }
            self.outliers.push(line);
        }
        Some(comparison)
    }

    fn print(&self, title: &str) {
        println!("\n== {title}");
        println!(
            "{:<18} {:<8} {:>8} {:>10} {:>14} {:>9}",
            "class", "path", "profiles", "samples", "max R/G/B", "% > 1"
        );
        for (class, totals) in &self.classes {
            for (label, stats) in PATHS.iter().zip(totals) {
                if stats.profiles == 0 {
                    continue;
                }
                println!(
                    "{:<18} {:<8} {:>8} {:>10} {:>14} {:>9.3}",
                    class,
                    label,
                    stats.profiles,
                    stats.samples,
                    format!("{:?}", stats.max),
                    percent(stats.above_one, stats.samples)
                );
            }
        }
        println!("rejected by both: {}", self.rejected_by_both);
        for (label, list) in [
            ("accepted only by ours", &self.only_ours),
            ("accepted only by moxcms", &self.only_theirs),
            (
                "max difference > 2 against the former transforms",
                &self.outliers,
            ),
        ] {
            println!("{label}: {}", list.len());
            for line in list {
                println!("  {line}");
            }
        }
    }
}

fn percent(part: usize, total: usize) -> f64 {
    100.0 * part as f64 / total.max(1) as f64
}

#[test]
fn bundled_profiles_match_moxcms() {
    let mut report = Report::default();
    for (name, data, channels) in [
        ("CGATS001Compat-v2-micro", CGATS, 4),
        ("sRGB-v2-magic", SRGB_V2, 3),
        ("sRGB-v4", SRGB_V4, 3),
        ("sGrey-v2-magic", GREY_V2, 1),
        ("sGrey-v4", GREY_V4, 1),
    ] {
        let comparison = report
            .add(name, data, channels)
            .expect("both accept the profile");
        // Fixed-point rounding of moxcms' LUT interpolation adds up to 3 levels.
        assert!(comparison.max_diff() <= 3, "{name}: {comparison:?}");
        let float = comparison.path("float").expect("moxcms converts in float");
        assert!(float.max_diff() <= 1, "{name}: {comparison:?}");
    }
    report.print("bundled profiles");
}

/// PCS XYZ nodes of a gamma 2.2 RGB space with the sRGB colorants, on a grid of `points`.
fn rgb_xyz_node(points: usize) -> impl Fn(&[usize]) -> [u16; 3] {
    const COLORANTS: [[f64; 3]; 3] = [
        [0.4361, 0.3851, 0.1431],
        [0.2225, 0.7169, 0.0606],
        [0.0139, 0.0971, 0.7141],
    ];
    move |node| {
        let rgb = [node[0], node[1], node[2]].map(|v| (v as f64 / (points - 1) as f64).powf(2.2));
        COLORANTS.map(|row| {
            let xyz: f64 = row.iter().zip(rgb).map(|(c, v)| c * v).sum();
            (xyz * 32768.0).round() as u16
        })
    }
}

/// Legacy (`mft2`) PCS Lab nodes of a simple CMYK printing model, on a grid of `points`.
fn cmyk_lab_node(points: usize) -> impl Fn(&[usize]) -> [u16; 3] {
    move |node| {
        let [c, m, y, k] = [node[0], node[1], node[2], node[3]].map(|v| v as f64 / (points - 1) as f64);
        let lightness = (1.0 - k) * (1.0 - 0.35 * c) * (1.0 - 0.3 * m) * (1.0 - 0.1 * y);
        let a = 0x8000 as f64 + 0x2800 as f64 * (m - 0.6 * c);
        let b = 0x8000 as f64 + 0x2800 as f64 * (y - 0.5 * c - 0.2 * m);
        [lightness * 65280.0, a, b].map(|value| value.round() as u16)
    }
}

/// A version 4 `mAB ` RGB tag: gamma 2 A curves, a 5-point CLUT of [`rgb_xyz_node`] and
/// B curves stored as three-entry `curv` tables, each 18 bytes padded to 20.
fn mab_rgb_tag() -> Vec<u8> {
    let mut body = Vec::new();
    let b_offset = 32 + body.len();
    for table in [[0, 0x7000, 0xffff], [0, 0x8000, 0xffff], [0, 0x9000, 0xffff]] {
        body.extend_from_slice(&curv(&table));
        body.extend_from_slice(&[0; 2]);
    }
    let clut_offset = 32 + body.len();
    let mut grid = [0u8; 20];
    grid[..3].fill(5);
    grid[16] = 2;
    body.extend_from_slice(&grid);
    let node = rgb_xyz_node(5);
    for index in 0..125usize {
        for value in node(&[index / 25, (index / 5) % 5, index % 5]) {
            body.extend_from_slice(&value.to_be_bytes());
        }
    }
    // The CLUT is padded to four bytes as well.
    body.resize(body.len().next_multiple_of(4), 0);
    let a_offset = 32 + body.len();
    for _ in 0..3 {
        body.extend_from_slice(&para(0, &[2.0]));
    }
    let mut tag = b"mAB \0\0\0\0".to_vec();
    tag.extend_from_slice(&[3, 3, 0, 0]);
    for offset in [b_offset, 0, 0, clut_offset, a_offset] {
        tag.extend_from_slice(&(offset as u32).to_be_bytes());
    }
    tag.extend_from_slice(&body);
    tag
}

/// Synthetic LUT profiles of every supported tag type, compared like the bundled ones.
/// moxcms keys the legacy Lab encoding on the profile version rather than the tag type
/// (ICC.1: always for `mft2`, never for `mft1`), so `mft2` is tested in version 2 profiles
/// and `mft1`/`mAB ` in version 4 ones, where both read the tags alike.
#[test]
fn synthetic_profiles_match_moxcms() {
    let version = |mut data: Vec<u8>, major: u8| {
        data[8] = major;
        data[9] = if major == 2 { 0x10 } else { 0x20 };
        data
    };
    let a2b0 = |space: &[u8; 4], pcs: &[u8; 4], tag: Vec<u8>, major: u8| {
        version(build_profile(space, pcs, &[(b"A2B0", tag)]), major)
    };
    let profiles = [
        ("mft1 RGB XYZ v4", a2b0(b"RGB ", b"XYZ ", lut8(3, 9, rgb_xyz_node(9)), 4), 3),
        ("mft2 RGB XYZ v2", a2b0(b"RGB ", b"XYZ ", lut16(3, 9, rgb_xyz_node(9)), 2), 3),
        ("mft2 CMYK Lab v2", a2b0(b"CMYK", b"Lab ", lut16(4, 5, cmyk_lab_node(5)), 2), 4),
        ("mAB RGB XYZ v4", a2b0(b"RGB ", b"XYZ ", mab_rgb_tag(), 4), 3),
    ];
    let mut report = Report::default();
    for (name, data, channels) in &profiles {
        let Some(comparison) = report.add(name, data, *channels) else {
            report.print("synthetic profiles");
            panic!("{name}: not accepted by both");
        };
        assert!(comparison.max_diff() <= 3, "{name}: {comparison:?}");
        // The steep dark end of the synthetic gamma 2.2 nodes leaves up to 2 levels
        // between the two sampled grids.
        let float = comparison.path("float").expect("moxcms converts in float");
        assert!(float.max_diff() <= 2, "{name}: {comparison:?}");
    }
    report.print("synthetic profiles");

    // `mft2` with Lab device values: ICC.1 and LittleCMS read them in the legacy encoding
    // of the table (0xFF00 is L* = 100), moxcms reads them unscaled, which moves L* by up
    // to 0.4 and a*/b* by up to 0.5 and changes clipped colours a lot. So an identity
    // `mft2` is compared with the identity `mAB ` instead, which both engines agree on.
    let lab_identity = |node: &[usize]| [node[0], node[1], node[2]].map(|v| (v * 0xffff) as u16);
    let legacy = a2b0(b"Lab ", b"Lab ", lut16(3, 2, lab_identity), 2);
    let input = samples(3);
    let convert = |data: &[u8]| {
        let mut output = vec![0; input.len()];
        ICCProfile::new(data, 3)
            .expect("profile parses")
            .convert(&input, &mut output)
            .expect("converts");
        output
    };
    let (stats, worst) = compare_pixels(
        &input,
        &convert(&legacy),
        &convert(&lab_identity_profile()),
        3,
    );
    println!(
        "mft2 Lab Lab v2 against the identity mAB: max {:?}, {:.2} % > 1, worst {:?} -> {:?}, mAB {:?}",
        stats.max,
        percent(stats.above_one, stats.samples),
        worst.input,
        worst.ours,
        worst.theirs
    );
    assert!(stats.max_diff() <= 1, "{stats:?} {worst:?}");
}

/// The profile moxcms converted PDF `/Lab` colours with (the former `assets/LAB.icc`):
/// Lab data and PCS, `AToB0` with identity B curves only. moxcms ignored the white point
/// and `/Range`.
fn lab_identity_profile() -> Vec<u8> {
    let mut a2b0 = b"mAB \0\0\0\0".to_vec();
    a2b0.extend_from_slice(&[3, 3, 0, 0]);
    a2b0.extend_from_slice(&32u32.to_be_bytes());
    a2b0.extend_from_slice(&[0; 16]);
    for _ in 0..3 {
        a2b0.extend_from_slice(&para(0, &[1.0]));
    }
    build_profile(b"Lab ", b"Lab ", &[(b"A2B0", a2b0)])
}

const D50_WHITE: [f32; 3] = [0.9642, 1.0, 0.8249];

/// The whole 8-bit a*/b* range. `LabTransform` clamps a* and b* to `/Range` and moxcms
/// did not, so the comparisons use a range that clamps nothing.
const FULL_RANGE: [f32; 4] = [-128.0, 127.0, -128.0, 127.0];

/// An 8-bit PDF `/Lab` colour as L*a*b*.
fn decode_lab([l, a, b]: [u8; 3]) -> [f32; 3] {
    [
        f32::from(l) * (100.0 / 255.0),
        f32::from(a) - 128.0,
        f32::from(b) - 128.0,
    ]
}

/// The pixels of `input`, `ours` and `theirs` for which `keep` holds.
fn select(
    input: &[u8],
    ours: &[u8],
    theirs: &[u8],
    keep: impl Fn([u8; 3]) -> bool,
) -> [Vec<u8>; 3] {
    let mut subset = [Vec::new(), Vec::new(), Vec::new()];
    for (index, pixel) in input.as_chunks::<3>().0.iter().enumerate() {
        if keep(*pixel) {
            let range = 3 * index..3 * index + 3;
            subset[0].extend_from_slice(pixel);
            subset[1].extend_from_slice(&ours[range.clone()]);
            subset[2].extend_from_slice(&theirs[range]);
        }
    }
    subset
}

/// PDF `/Lab` is converted per pixel. moxcms interpolated the identity Lab profile on a
/// 33-point grid in gamma-encoded sRGB, which deviates near the gamut boundary, and it
/// ignored the white point. Sampling the same pipeline on that grid reproduces moxcms.
#[test]
fn pdf_lab_matches_moxcms_on_its_grid() {
    let oracle = Oracle::new(&lab_identity_profile(), 3).expect("moxcms accepts the profile");
    let input = samples(3);
    let convert = |transform: &Option<Arc<Transform8BitExecutor>>| {
        let mut output = vec![0; input.len()];
        transform
            .as_ref()
            .expect("moxcms converts Lab")
            .transform(&input, &mut output)
            .expect("moxcms converts");
        output
    };
    let fixed = convert(&oracle.convert);
    let float = convert(&oracle.convert_float);

    let d50 = LabTransform::new(D50_WHITE, FULL_RANGE);
    let grid = Grid::<3>::sample(33, |value| {
        let lab = [
            value[0] * 100.0,
            value[1] * 255.0 - 128.0,
            value[2] * 255.0 - 128.0,
        ];
        d50.to_linear_srgb(lab).map(srgb_encode)
    });
    let sampled: Vec<u8> = input
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|pixel| grid.eval(*pixel))
        .collect();
    let (stats, worst) = compare_pixels(&input, &sampled, &float, 3);
    println!("\n== PDF /Lab against moxcms with the identity Lab profile");
    println!(
        "D50 on moxcms' 33-point grid against moxcms float: max {:?}, {:.2} % > 1, worst {:?} -> ours {:?}, moxcms {:?}",
        stats.max,
        percent(stats.above_one, stats.samples),
        worst.input,
        worst.ours,
        worst.theirs
    );
    assert!(stats.max_diff() <= 2, "{stats:?} {worst:?}");

    let in_gamut = |pixel| {
        d50.to_linear_srgb(decode_lab(pixel))
            .iter()
            .all(|value| (-1e-4..=1.0001).contains(value))
    };
    println!(
        "{} samples, {} within the sRGB gamut for D50",
        stats.samples,
        input
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|pixel| in_gamut(**pixel))
            .count()
    );
    for (label, white) in [
        ("D50", D50_WHITE),
        ("D65", [0.9505, 1.0, 1.089]),
        ("E", [1.0, 1.0, 1.0]),
    ] {
        let mut ours = vec![0; input.len()];
        LabTransform::new(white, FULL_RANGE)
            .convert(&input, &mut ours)
            .expect("converts");
        for (oracle, theirs) in [("fixed", &fixed), ("float", &float)] {
            for gamut in [true, false] {
                let [input, ours, theirs] =
                    select(&input, &ours, theirs, |pixel| in_gamut(pixel) == gamut);
                let (stats, worst) = compare_pixels(&input, &ours, &theirs, 3);
                println!(
                    "white {label}, per pixel against moxcms {oracle}, {}: max {:?}, {:.2} % > 1, worst {:?} -> ours {:?}, moxcms {:?}",
                    if gamut { "in gamut" } else { "out of gamut" },
                    stats.max,
                    percent(stats.above_one, stats.samples),
                    worst.input,
                    worst.ours,
                    worst.theirs
                );
            }
        }
    }
}

/// The ICC profiles of a corpus: embedded in PDFs or stored as `.icc`/`.icm` files.
#[derive(Default)]
struct Corpus {
    pdfs: usize,
    loaded_pdfs: usize,
    profile_files: usize,
    /// Name, profile data and the number of components (`/N` or from the header).
    profiles: Vec<(String, Vec<u8>, usize)>,
}

/// Collects the ICC profiles of the PDFs and profile files in `directory`.
fn collect_profiles(directory: &std::path::Path, corpus: &mut Corpus) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();

    for path in paths {
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let file = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if extension == "icc" || extension == "icm" {
            let Ok(data) = std::fs::read(&path) else {
                continue;
            };
            corpus.profile_files += 1;
            let channels = match data.get(16..20) {
                Some(b"GRAY") => 1,
                Some(b"CMYK" | b"4CLR") => 4,
                _ => 3,
            };
            corpus.profiles.push((file, data, channels));
            continue;
        }
        if extension != "pdf" {
            continue;
        }
        corpus.pdfs += 1;
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(pdf) = Pdf::new(bytes) else {
            continue;
        };
        corpus.loaded_pdfs += 1;
        for object in pdf.objects() {
            let Object::Stream(stream) = object else {
                continue;
            };
            let Some(channels) = stream.dict().get::<usize>(N) else {
                continue;
            };
            let Ok(data) = stream.decoded() else {
                continue;
            };
            if data.get(36..40) == Some(b"acsp".as_slice()) {
                let id = stream.obj_id();
                let name = format!("{file} {} {}", id.obj_number, id.gen_number);
                corpus.profiles.push((name, data.into_owned(), channels));
            }
        }
    }
}

#[test]
fn corpus_profiles_match_moxcms() {
    let Ok(directories) = std::env::var("RENTNERPDF_ICC_CORPUS") else {
        println!("skipped: RENTNERPDF_ICC_CORPUS is not set");
        return;
    };
    let mut corpus = Corpus::default();
    for directory in directories.split(';').filter(|part| !part.is_empty()) {
        collect_profiles(std::path::Path::new(directory), &mut corpus);
    }
    let mut report = Report::default();
    let mut seen = HashSet::new();
    for (name, data, channels) in &corpus.profiles {
        if seen.insert((data.clone(), *channels)) {
            report.add(name, data, *channels);
        }
    }
    println!(
        "\n{} PDFs ({} loaded), {} profile files, {} profiles, {} distinct (profile, N) pairs",
        corpus.pdfs,
        corpus.loaded_pdfs,
        corpus.profile_files,
        corpus.profiles.len(),
        seen.len()
    );
    report.print("corpus profiles");
    assert!(
        !corpus.profiles.is_empty(),
        "no ICC profiles found in {directories}"
    );
}
