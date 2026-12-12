//! Differential tests of the JPEG 2000 decoder against `hayro-jpeg2000` 0.6.0, the release it
//! is adapted from (a dev-dependency without its `simd` feature).
//!
//! Both decoders run on the same input with the same settings: lenient, palette indices
//! unresolved and the same target resolution. They must agree on everything the PDF filter
//! reads (dimensions, colour space, alpha, bit depths, every decoded sample bit for bit and the
//! interleaved 8-bit output), or fail at the same stage with the same error.
//!
//! - [`synthetic_reversible_images_match_upstream`] runs on generated codestreams and JP2 files
//!   that only use integer-exact arithmetic (5/3 wavelet, RCT, no colour conversion), so it
//!   holds even when Cargo unifies the dev-dependency with the `simd` feature that the `hayro`
//!   dev-dependency of `rentnerpdf` enables in workspace builds.
//! - [`synthetic_irreversible_images_match_upstream_scalar_path`] adds the 9/7 wavelet, the ICT
//!   and the sYCC, YCCK and CIELab conversions. Upstream's SIMD path fuses multiply-adds there,
//!   so this test is ignored and has to run without the workspace's feature unification:
//!   `cargo test codec::jpx -- --ignored`.
//! - [`corpus_matches_upstream`] decodes real files from the directories listed in
//!   `RENTNERPDF_CODEC_CORPUS` (separated by `;`) and is skipped when that variable is unset:
//!   `.jp2`, `.j2k`, `.j2c`, `.jpx`, `.jpf` and `.jpc` files directly, and every stream of a
//!   PDF whose filter chain ends in `JPXDecode`. Run it like the ignored test, preferably with
//!   `--release`.
//!
//! Raw codestreams are also decoded with a channel count, as the PDF filter does
//! (`Image::from_codestream`). A panic of the in-tree decoder always fails a test. Where the
//! decoders differ on purpose (see the module documentation of `codec::jpx`), the run counts
//! as a deliberate deviation, by its reason: upstream panics, a resource limit or a malformed
//! marker segment rejects the input, or the input has a feature the in-tree decoder handles
//! differently.

use super::jp2::ImageBoxes;
use super::jp2::r#box::{
    CHANNEL_DEFINITION, COLOUR_SPECIFICATION, CONTIGUOUS_CODESTREAM, JP2_HEADER, PALETTE,
};
use super::jp2::cdef::{ChannelAssociation, ChannelType};
use super::reader::BitReader;
use super::{CODESTREAM_MAGIC, ColorSpace, DecoderContext, Image, JP2_MAGIC, j2c, jp2};
use crate::interpreter::syntax::Pdf;
use crate::interpreter::syntax::filter::Filter;
use crate::interpreter::syntax::object::stream::ImageDecodeParams;
use crate::interpreter::syntax::object::{Dict, Object};
use std::collections::BTreeMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// Generated images per family; each is also decoded at a reduced target resolution.
const SYNTHETIC_CASES: u32 = 400;

#[test]
fn synthetic_reversible_images_match_upstream() {
    let tally = run_synthetic(Family::Reversible, 0x5EED_0001);
    tally.assert_agreement("synthetic reversible images");
    assert!(
        tally.decoded > SYNTHETIC_CASES as usize / 2,
        "too few generated images decode: {tally}"
    );
    assert!(
        tally.varied > 0,
        "no generated image has varying samples: {tally}"
    );
}

#[test]
#[ignore = "needs upstream's scalar path: cargo test codec::jpx -- --ignored"]
fn synthetic_irreversible_images_match_upstream_scalar_path() {
    let tally = run_synthetic(Family::Irreversible, 0x5EED_0002);
    tally.assert_agreement("synthetic irreversible images");
    assert!(
        tally.decoded > SYNTHETIC_CASES as usize / 2,
        "too few generated images decode: {tally}"
    );
}

#[test]
fn corpus_matches_upstream() {
    let Ok(directories) = std::env::var("RENTNERPDF_CODEC_CORPUS") else {
        return;
    };

    let mut files = Vec::new();
    for directory in directories
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        collect_files(Path::new(directory), &mut files);
    }
    files.sort();

    let mut tally = Tally::default();
    for path in &files {
        let Ok(data) = std::fs::read(path) else {
            continue;
        };
        let label = path.display().to_string();

        if has_extension(path, &["pdf"]) {
            tally.pdfs += 1;
            for (index, codestream) in jpx_streams(&data, &mut tally).iter().enumerate() {
                compare_at_two_resolutions(&format!("{label} #{index}"), codestream, &mut tally);
            }
        } else {
            compare_at_two_resolutions(&label, &data, &mut tally);
        }
    }

    eprintln!("JPEG 2000 corpus: {} files, {tally}", files.len());
    tally.assert_agreement("corpus");
}

/// The result of one decoder on one input, reduced to what the PDF filter can observe.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// Parsing the headers failed with this error.
    Rejected(String),
    /// The headers were parsed, but decoding failed with this error.
    Failed(Header, String),
    Decoded(Header, Samples),
    Panicked,
}

#[derive(Debug, PartialEq)]
struct Header {
    width: u32,
    height: u32,
    color_space: ColorSpace,
    has_alpha: bool,
    original_bit_depth: u8,
}

#[derive(PartialEq)]
struct Samples {
    /// The bit depth and the sample bits of every component.
    components: Vec<(u8, Vec<u32>)>,
    /// The output of `data_u8`.
    interleaved: Vec<u8>,
}

impl fmt::Debug for Samples {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let depths = self
            .components
            .iter()
            .map(|(depth, _)| *depth)
            .collect::<Vec<_>>();
        write!(
            f,
            "{} components with bit depths {depths:?}, {} interleaved bytes",
            self.components.len(),
            self.interleaved.len()
        )
    }
}

impl Samples {
    fn varies(&self) -> bool {
        self.components
            .iter()
            .any(|(_, samples)| samples.windows(2).any(|pair| pair[0] != pair[1]))
    }
}

fn decode_in_tree(
    data: &[u8],
    target_resolution: Option<(u32, u32)>,
    channels: Option<u8>,
) -> Outcome {
    catch_unwind(AssertUnwindSafe(|| {
        let image = match channels {
            Some(channels) => Image::from_codestream(data, channels, target_resolution),
            None => Image::new(data, target_resolution),
        };
        let image = match image {
            Ok(image) => image,
            Err(error) => return Outcome::Rejected(error.to_string()),
        };
        let header = Header {
            width: image.width(),
            height: image.height(),
            color_space: image.color_space().clone(),
            has_alpha: image.has_alpha(),
            original_bit_depth: image.original_bit_depth(),
        };

        let mut context = DecoderContext::default();
        match image.decode(&mut context) {
            Ok(decoded) => Outcome::Decoded(
                header,
                Samples {
                    components: decoded
                        .components()
                        .iter()
                        .map(|c| {
                            (
                                c.bit_depth,
                                c.samples().iter().map(|v| v.to_bits()).collect(),
                            )
                        })
                        .collect(),
                    interleaved: decoded.data_u8().unwrap_or_default(),
                },
            ),
            Err(error) => Outcome::Failed(header, error.to_string()),
        }
    }))
    .unwrap_or(Outcome::Panicked)
}

fn decode_upstream(
    data: &[u8],
    target_resolution: Option<(u32, u32)>,
    channels: Option<u8>,
) -> Outcome {
    catch_unwind(AssertUnwindSafe(|| {
        let settings = hayro_jpeg2000::DecodeSettings {
            resolve_palette_indices: false,
            strict: false,
            target_resolution,
            cancel: None,
        };
        let image = match channels {
            Some(channels) => hayro_jpeg2000::Image::from_codestream(data, channels, &settings),
            None => hayro_jpeg2000::Image::new(data, &settings),
        };
        let image = match image {
            Ok(image) => image,
            Err(error) => return Outcome::Rejected(error.to_string()),
        };
        let header = Header {
            width: image.width(),
            height: image.height(),
            color_space: upstream_color_space(image.color_space()),
            has_alpha: image.has_alpha(),
            original_bit_depth: image.original_bit_depth(),
        };

        let mut context = hayro_jpeg2000::DecoderContext::default();
        match image.decode(&mut context) {
            Ok(decoded) => Outcome::Decoded(
                header,
                Samples {
                    components: decoded
                        .components()
                        .iter()
                        .map(|c| {
                            (
                                c.bit_depth(),
                                c.samples().iter().map(|v| v.to_bits()).collect(),
                            )
                        })
                        .collect(),
                    interleaved: decoded.data_u8().unwrap_or_default(),
                },
            ),
            Err(error) => Outcome::Failed(header, error.to_string()),
        }
    }))
    .unwrap_or(Outcome::Panicked)
}

/// Upstream's colour space without the ICC profile, which the in-tree decoder does not carry.
fn upstream_color_space(color_space: &hayro_jpeg2000::ColorSpace) -> ColorSpace {
    match color_space {
        hayro_jpeg2000::ColorSpace::Gray => ColorSpace::Gray,
        hayro_jpeg2000::ColorSpace::RGB => ColorSpace::Rgb,
        hayro_jpeg2000::ColorSpace::CMYK => ColorSpace::Cmyk,
        hayro_jpeg2000::ColorSpace::Unknown { num_channels } => ColorSpace::Unknown {
            num_channels: *num_channels,
        },
        hayro_jpeg2000::ColorSpace::Icc { num_channels, .. } => ColorSpace::Icc {
            num_channels: *num_channels,
        },
    }
}

/// The agreement of both decoders over a set of inputs.
#[derive(Default)]
struct Tally {
    inputs: usize,
    /// Decoder runs compared: every input at full resolution, decoded ones also reduced.
    runs: usize,
    /// Runs both decoders decoded identically.
    decoded: usize,
    /// Identically decoded runs whose samples are not all equal.
    varied: usize,
    /// Runs both decoders rejected or failed identically.
    failed: usize,
    /// Runs on which the in-tree decoder panicked; each is also a mismatch.
    panicked: usize,
    /// Runs on which the decoders differ on purpose, by reason.
    deviations: BTreeMap<&'static str, usize>,
    pdfs: usize,
    /// PDFs that could not be opened (or whose parser panicked).
    unreadable_pdfs: usize,
    mismatches: Vec<String>,
}

impl Tally {
    fn assert_agreement(&self, what: &str) {
        assert_eq!(
            self.panicked, 0,
            "the in-tree JPEG 2000 decoder panicked on {what}: {self}"
        );
        assert!(
            self.mismatches.is_empty(),
            "the in-tree JPEG 2000 decoder disagrees with upstream on {what}: {self}\n{}",
            self.mismatches
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

impl fmt::Display for Tally {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} inputs, {} runs: {} decoded identically ({} with varying samples), {} failed \
             identically, {} deliberate deviations {:?}, {} in-tree panics, {} mismatches",
            self.inputs,
            self.runs,
            self.decoded,
            self.varied,
            self.failed,
            self.deviations.values().sum::<usize>(),
            self.deviations,
            self.panicked,
            self.mismatches.len()
        )?;
        if self.pdfs > 0 {
            write!(
                f,
                "; {} PDFs, {} unreadable",
                self.pdfs, self.unreadable_pdfs
            )?;
        }
        Ok(())
    }
}

/// Compare both decoders at full resolution and, if the image decodes, at a third of its size.
/// Raw codestreams are also compared with their components as colour channels, and with the
/// last one as alpha.
fn compare_at_two_resolutions(label: &str, data: &[u8], tally: &mut Tally) {
    tally.inputs += 1;
    let features = Features::of(data);

    let components = data
        .starts_with(CODESTREAM_MAGIC)
        .then(|| j2c::parse_raw(data, None).ok())
        .flatten()
        .and_then(|codestream| u8::try_from(codestream.header.component_infos.len()).ok());
    let channel_counts = components
        .map(|components| vec![components, components.saturating_sub(1)])
        .unwrap_or_default();

    for channels in std::iter::once(None).chain(channel_counts.into_iter().map(Some)) {
        let label = match channels {
            Some(channels) => format!("{label} with {channels} channels"),
            None => label.to_owned(),
        };
        if channels == Some(0) {
            continue;
        }

        if let Some((width, height)) = compare(&label, data, None, channels, &features, tally) {
            let target = ((width / 3).max(1), (height / 3).max(1));
            compare(
                &format!("{label} at {target:?}"),
                data,
                Some(target),
                channels,
                &features,
                tally,
            );
        }
    }
}

/// Compare both decoders on one input and return the image size if the in-tree decoder
/// decoded it, identically to upstream or with a deliberate deviation.
fn compare(
    label: &str,
    data: &[u8],
    target_resolution: Option<(u32, u32)>,
    channels: Option<u8>,
    features: &Features,
    tally: &mut Tally,
) -> Option<(u32, u32)> {
    let in_tree = decode_in_tree(data, target_resolution, channels);
    let upstream = decode_upstream(data, target_resolution, channels);
    tally.runs += 1;

    if matches!(in_tree, Outcome::Panicked) {
        tally.panicked += 1;
        tally.mismatches.push(format!(
            "{label}: the in-tree decoder panicked, upstream {upstream:?}"
        ));
        return None;
    }

    if in_tree != upstream {
        let Some(reason) = deliberate_deviation(&in_tree, &upstream, channels, features) else {
            tally.mismatches.push(format!(
                "{label}: {}",
                describe_difference(&in_tree, &upstream)
            ));
            return None;
        };

        *tally.deviations.entry(reason).or_default() += 1;
        // Shown with `--nocapture`.
        println!(
            "deliberate deviation ({reason}) on {label}: {}",
            describe_difference(&in_tree, &upstream)
        );
        return match in_tree {
            Outcome::Decoded(header, _) => Some((header.width, header.height)),
            _ => None,
        };
    }

    match in_tree {
        Outcome::Decoded(header, samples) => {
            tally.decoded += 1;
            if samples.varies() {
                tally.varied += 1;
            }
            Some((header.width, header.height))
        }
        Outcome::Rejected(_) | Outcome::Failed(..) | Outcome::Panicked => {
            tally.failed += 1;
            None
        }
    }
}

/// Errors of the in-tree decoder's resource limits, which upstream does not have.
const LIMIT_ERRORS: [&str; 3] = [
    "decoding needs too much memory",
    "image has more tiles than can be addressed",
    "code-block has more magnitude bitplanes than supported",
];

/// Errors for marker segments that upstream misreads instead of rejecting.
const MALFORMED_MARKER_ERRORS: [&str; 3] = [
    "failed to parse QCD marker",
    "failed to parse QCC marker",
    "failed to parse CRG marker",
];

/// Why the outcomes of both decoders differ on purpose, if they do.
fn deliberate_deviation(
    in_tree: &Outcome,
    upstream: &Outcome,
    channels: Option<u8>,
    features: &Features,
) -> Option<&'static str> {
    if matches!(upstream, Outcome::Panicked) {
        return Some("upstream panics");
    }

    if let Outcome::Rejected(error) | Outcome::Failed(_, error) = in_tree {
        if LIMIT_ERRORS.contains(&error.as_str()) {
            return Some("resource limit");
        }
        if MALFORMED_MARKER_ERRORS.contains(&error.as_str()) {
            return Some("malformed marker segment");
        }
        if error == "invalid image dimensions"
            && matches!(
                upstream,
                Outcome::Decoded(header, _) | Outcome::Failed(header, _)
                    if header.width == 0 || header.height == 0
            )
        {
            return Some("empty image");
        }
    }

    features.deviation(channels)
}

/// What an input contains that the in-tree decoder handles differently from upstream.
#[derive(Default)]
struct Features {
    /// Tile-part headers with COD or COC markers, which override all coding parameters of
    /// their tile.
    tile_part_coding_markers: bool,
    /// Channel definitions that do not describe every component once, or opacity that is not
    /// the last channel or belongs to a single colour.
    non_canonical_channel_definitions: bool,
    /// A `colr` box of method 3.
    any_icc_profile: bool,
    /// A palette for a codestream with more than one component.
    palette_with_several_components: bool,
    /// A converted colour encoding (sYCC, YCCK or CIELab) with components of different
    /// precision.
    mixed_precision_conversion: bool,
    /// Three components with subsampled chroma, which a raw codestream decodes as sYCC.
    subsampled_chroma: bool,
}

impl Features {
    fn of(data: &[u8]) -> Self {
        let mut features = Self::default();
        let is_jp2 = data.starts_with(JP2_MAGIC);
        let (codestream, header_boxes) = if is_jp2 {
            jp2_parts(data)
        } else {
            (Some(data), Vec::new())
        };
        let Some(codestream) = codestream else {
            return features;
        };
        let Ok(parsed) = j2c::parse_raw(codestream, None) else {
            return features;
        };
        let infos = &parsed.header.component_infos;

        features.tile_part_coding_markers = has_tile_part_coding_markers(codestream);
        let subsampling = infos
            .iter()
            .map(|info| {
                (
                    info.size_info.horizontal_resolution,
                    info.size_info.vertical_resolution,
                )
            })
            .collect::<Vec<_>>();
        features.subsampled_chroma = matches!(
            subsampling.as_slice(),
            [y, cb, cr] if cb == cr && cb != y && cb.0 >= y.0 && cb.1 >= y.1
        );

        let header_box = |box_type: u32| {
            header_boxes
                .iter()
                .find(|(t, _)| *t == box_type)
                .map(|(_, data)| *data)
        };
        let colr = header_box(COLOUR_SPECIFICATION);
        let converted = match colr {
            None => !is_jp2 && features.subsampled_chroma,
            Some(colr) => {
                colr.first() == Some(&1) && matches!(colr.get(3..7), Some([0, 0, 0, 13 | 14 | 18]))
            }
        };
        let precisions_differ = infos
            .windows(2)
            .any(|pair| pair[0].size_info.precision != pair[1].size_info.precision);
        features.mixed_precision_conversion = converted && precisions_differ;
        features.any_icc_profile = colr.is_some_and(|colr| colr.first() == Some(&3));
        features.palette_with_several_components =
            header_box(PALETTE).is_some() && infos.len() != 1;

        let mut boxes = ImageBoxes::default();
        if let Some(cdef) = header_box(CHANNEL_DEFINITION)
            && jp2::cdef::parse(&mut boxes, cdef).is_ok()
            && let Some(cdef) = boxes.channel_definition
        {
            let definitions = &cdef.channel_definitions;
            let is_opacity = |definition: &jp2::cdef::ChannelDefinition| {
                definition.channel_type == ChannelType::Opacity
            };
            features.non_canonical_channel_definitions = definitions.len() != infos.len()
                || definitions.iter().any(|definition| {
                    is_opacity(definition)
                        && definition.association != ChannelAssociation::WholeImage
                })
                || (definitions.iter().any(is_opacity)
                    && !definitions.last().is_some_and(is_opacity));
        }

        features
    }

    fn deviation(&self, channels: Option<u8>) -> Option<&'static str> {
        if self.tile_part_coding_markers {
            Some("tile-part coding parameters")
        } else if self.non_canonical_channel_definitions {
            Some("non-canonical channel definitions")
        } else if self.any_icc_profile {
            Some("colr method 3")
        } else if self.palette_with_several_components {
            Some("palette with several components")
        } else if self.mixed_precision_conversion {
            Some("mixed precisions in a colour conversion")
        } else if channels == Some(3) && self.subsampled_chroma {
            Some("sYCC with a channel count")
        } else {
            None
        }
    }
}

/// The type and content of each box in the header box of a JP2 file.
type HeaderBoxes<'a> = Vec<(u32, &'a [u8])>;

/// The codestream and the header boxes of a JP2 file.
fn jp2_parts(data: &[u8]) -> (Option<&[u8]>, HeaderBoxes<'_>) {
    let mut reader = BitReader::new(data);
    let mut codestream = None;
    let mut header_boxes = Vec::new();

    while !reader.at_end() {
        let Some(current) = jp2::r#box::read(&mut reader) else {
            break;
        };

        match current.box_type {
            JP2_HEADER => {
                let mut header_reader = BitReader::new(current.data);
                while !header_reader.at_end() {
                    let Some(child) = jp2::r#box::read(&mut header_reader) else {
                        break;
                    };
                    header_boxes.push((child.box_type, child.data));
                }
            }
            CONTIGUOUS_CODESTREAM => codestream = Some(current.data),
            _ => {}
        }
    }

    (codestream, header_boxes)
}

/// Whether a tile-part header of the codestream has a COD or COC marker.
fn has_tile_part_coding_markers(codestream: &[u8]) -> bool {
    let read_u16 = |position: usize| {
        codestream
            .get(position..position + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let read_u32 = |position: usize| {
        codestream
            .get(position..position + 4)
            .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };

    // After SOC, the main header's marker segments up to the first SOT.
    let mut position = 2;
    while let Some(marker) = read_u16(position) {
        match marker {
            0xFF90 => {
                let Some(tile_part_length) = read_u32(position + 6) else {
                    return false;
                };
                let start = position;
                position += 12;

                while let Some(marker) = read_u16(position) {
                    match marker {
                        0xFF93 => break,
                        0xFF52 | 0xFF53 => return true,
                        _ => match read_u16(position + 2) {
                            Some(length) => position += 2 + usize::from(length),
                            None => return false,
                        },
                    }
                }

                if tile_part_length == 0 {
                    return false;
                }
                position = start + tile_part_length as usize;
            }
            0xFFD9 => return false,
            _ => match read_u16(position + 2) {
                Some(length) => position += 2 + usize::from(length),
                None => return false,
            },
        }
    }

    false
}

fn describe_difference(in_tree: &Outcome, upstream: &Outcome) -> String {
    let (Outcome::Decoded(in_tree_header, in_tree), Outcome::Decoded(upstream_header, upstream)) =
        (in_tree, upstream)
    else {
        return format!("in-tree {in_tree:?}, upstream {upstream:?}");
    };

    if in_tree_header != upstream_header {
        return format!("in-tree {in_tree_header:?}, upstream {upstream_header:?}");
    }

    let mut differing = 0_usize;
    let mut largest = 0.0_f32;
    for ((_, a), (_, b)) in in_tree.components.iter().zip(&upstream.components) {
        for (a, b) in a.iter().zip(b) {
            if a != b {
                differing += 1;
                largest = largest.max((f32::from_bits(*a) - f32::from_bits(*b)).abs());
            }
        }
    }
    let differing_bytes = in_tree
        .interleaved
        .iter()
        .zip(&upstream.interleaved)
        .filter(|(a, b)| a != b)
        .count();

    format!(
        "samples differ: in-tree {in_tree:?}, upstream {upstream:?}, {differing} samples differ \
         by up to {largest}, {differing_bytes} interleaved bytes differ"
    )
}

fn collect_files(directory: &Path, files: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else if has_extension(&path, &["pdf", "jp2", "j2k", "j2c", "jpx", "jpf", "jpc"]) {
            files.push(path);
        }
    }
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The input of the JPX filter of every stream whose filter chain ends in `JPXDecode`.
///
/// The filters before it are applied without their decode parameters, which no JPX stream of
/// the corpus needs; both decoders see the same bytes either way.
fn jpx_streams(data: &[u8], tally: &mut Tally) -> Vec<Vec<u8>> {
    let streams = catch_unwind(AssertUnwindSafe(|| {
        let Ok(pdf) = Pdf::new(data.to_vec()) else {
            return None;
        };

        let mut streams = Vec::new();
        for object in pdf.objects() {
            let Object::Stream(stream) = object else {
                continue;
            };
            let filters = stream.filters();
            let Some((Filter::JpxDecode, preceding)) = filters.split_last() else {
                continue;
            };

            let mut data = Some(stream.raw_data().into_owned());
            for (index, filter) in preceding.iter().enumerate() {
                if index == 0 && *filter == Filter::Crypt {
                    continue;
                }
                data = data.and_then(|data| {
                    filter
                        .apply(&data, &Dict::default(), &ImageDecodeParams::default())
                        .ok()
                        .map(|result| result.data.into_owned())
                });
            }
            streams.extend(data);
        }

        Some(streams)
    }));

    match streams {
        Ok(Some(streams)) => streams,
        _ => {
            tally.unreadable_pdfs += 1;
            Vec::new()
        }
    }
}

/// The generated inputs: [`Family::Reversible`] stays integer-exact, [`Family::Irreversible`]
/// adds the floating-point transforms and colour conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Reversible,
    Irreversible,
}

fn run_synthetic(family: Family, seed: u64) -> Tally {
    let mut rng = Rng(seed);
    let mut tally = Tally::default();

    for case in 0..SYNTHETIC_CASES {
        let (description, data) = synthetic_image(&mut rng, family);
        compare_at_two_resolutions(&format!("case {case} ({description})"), &data, &mut tally);
    }

    eprintln!("JPEG 2000 synthetic images ({family:?}): {tally}");
    tally
}

/// A small deterministic xorshift generator.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `low..=high`.
    fn range(&mut self, low: u32, high: u32) -> u32 {
        low + (self.next_u64() % u64::from(high - low + 1)) as u32
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.range(1, 100) <= percent
    }

    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.range(0, values.len() as u32 - 1) as usize]
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_u64() as u8).collect()
    }
}

#[derive(Clone, Copy)]
struct Component {
    precision: u8,
    signed: bool,
    dx: u8,
    dy: u8,
}

/// How a generated codestream is wrapped.
#[derive(Clone, Copy, Debug)]
enum Wrapper {
    Raw,
    /// A JP2 file without a colour specification.
    Plain,
    Greyscale,
    Srgb,
    Cmyk,
    /// An embedded ICC profile with this colour space signature.
    Icc(&'static [u8; 4]),
    /// An 8-bit palette with this many columns for a single index component.
    Palette(u8),
    Sycc,
    Ycck,
    CieLab,
}

impl Wrapper {
    /// The number of colour components the wrapper describes.
    fn colour_components(self, rng: &mut Rng) -> usize {
        match self {
            Self::Raw | Self::Plain => rng.range(1, 5) as usize,
            Self::Greyscale | Self::Palette(_) => 1,
            Self::Srgb | Self::Sycc | Self::CieLab => 3,
            Self::Cmyk | Self::Ycck => 4,
            Self::Icc(signature) => match signature {
                b"GRAY" => 1,
                b"CMYK" => 4,
                _ => 3,
            },
        }
    }
}

/// Generate a codestream with random packet data, optionally wrapped in a JP2 file and
/// optionally corrupted, together with a short description.
fn synthetic_image(rng: &mut Rng, family: Family) -> (String, Vec<u8>) {
    let mut wrappers = vec![
        Wrapper::Raw,
        Wrapper::Plain,
        Wrapper::Greyscale,
        Wrapper::Srgb,
        Wrapper::Cmyk,
        Wrapper::Icc(b"GRAY"),
        Wrapper::Icc(b"RGB "),
        Wrapper::Icc(b"CMYK"),
        Wrapper::Icc(b"XXXX"),
        Wrapper::Palette(3),
        Wrapper::Palette(1),
    ];
    if family == Family::Irreversible {
        wrappers.extend([Wrapper::Sycc, Wrapper::Ycck, Wrapper::CieLab]);
    }
    let wrapper = rng.pick(&wrappers);

    let colour_components = wrapper.colour_components(rng);
    let alpha = !matches!(wrapper, Wrapper::Raw | Wrapper::Palette(_)) && rng.chance(25);
    let num_components = colour_components + usize::from(alpha);

    let precision = rng.range(
        if matches!(wrapper, Wrapper::CieLab) {
            4
        } else {
            1
        },
        12,
    ) as u8;
    let mut components = vec![
        Component {
            precision,
            signed: false,
            dx: 1,
            dy: 1,
        };
        num_components
    ];
    if rng.chance(20) {
        // A differing component: another precision, signedness or subsampling. Only the last
        // component is subsampled, so a raw three-component codestream never becomes sYCC.
        let last = components.len() - 1;
        let component = &mut components[last];
        component.precision = rng.range(1, 12) as u8;
        component.signed = rng.chance(30);
        component.dx = rng.range(1, 2) as u8;
        component.dy = rng.range(1, 2) as u8;
    }
    if family == Family::Irreversible && num_components >= 3 && rng.chance(30) {
        // Subsampled chroma, which turns a raw three-component codestream into sYCC.
        for component in &mut components[1..3] {
            component.dx = 2;
            component.dy = 2;
        }
    }

    let reversible = family == Family::Reversible || rng.chance(30);
    let mct = num_components >= 3 && rng.chance(60);
    let mut codestream = codestream(rng, &components, reversible, mct);
    let mut description = format!(
        "{wrapper:?}, {num_components} components, precision {precision}, alpha {alpha}, \
         reversible {reversible}, mct {mct}"
    );

    if rng.chance(8) {
        // Corrupt a byte of the coding parameters or the first tile. The image size in SIZ
        // stays intact: a corrupted one can ask for gigabytes.
        let siz_end = 42 + 3 * components.len() as u32;
        let last = (codestream.len() as u32 - 1).min(siz_end + 120);
        let index = rng.range(siz_end, last) as usize;
        codestream[index] = rng.next_u64() as u8;
        description.push_str(&format!(", codestream byte {index} corrupted"));
    }

    let mut data = match wrapper {
        Wrapper::Raw => codestream,
        _ => {
            let mut data = jp2(rng, wrapper, &components, alpha, &codestream);
            if rng.chance(8) {
                // Corrupt a byte of the boxes before the codestream.
                let index = rng.range(0, (data.len() - codestream.len() - 9) as u32) as usize;
                data[index] = rng.next_u64() as u8;
                description.push_str(&format!(", JP2 byte {index} corrupted"));
            }
            data
        }
    };

    if rng.chance(8) {
        let len = rng.range(0, data.len() as u32 - 1) as usize;
        data.truncate(len);
        description.push_str(&format!(", cut at {len}"));
    }

    (description, data)
}

fn codestream(rng: &mut Rng, components: &[Component], reversible: bool, mct: bool) -> Vec<u8> {
    let x_offset = if rng.chance(25) { rng.range(1, 9) } else { 0 };
    let y_offset = if rng.chance(25) { rng.range(1, 9) } else { 0 };
    let width = x_offset + rng.range(1, 48);
    let height = y_offset + rng.range(1, 48);
    let (tile_width, tile_height, tile_x_offset, tile_y_offset) = if rng.chance(50) {
        (width, height, 0, 0)
    } else {
        (
            rng.range(10, 32),
            rng.range(10, 32),
            rng.range(0, x_offset),
            rng.range(0, y_offset),
        )
    };

    let levels = rng.range(0, 5) as u8;
    let layers = rng.range(1, 3) as u16;
    let guard_bits = rng.range(1, 2) as u8;
    let precincts = rng.chance(30);
    let coding_style = u8::from(precincts) | ((rng.range(0, 3) as u8) << 1);

    let mut out = vec![0xFF, 0x4F];

    // SIZ.
    put_u16(&mut out, 0xFF51);
    put_u16(&mut out, 38 + 3 * components.len() as u16);
    put_u16(&mut out, 0);
    for value in [
        width,
        height,
        x_offset,
        y_offset,
        tile_width,
        tile_height,
        tile_x_offset,
        tile_y_offset,
    ] {
        put_u32(&mut out, value);
    }
    put_u16(&mut out, components.len() as u16);
    for component in components {
        out.push((u8::from(component.signed) << 7) | (component.precision - 1));
        out.push(component.dx);
        out.push(component.dy);
    }

    // COD.
    put_u16(&mut out, 0xFF52);
    put_u16(
        &mut out,
        12 + if precincts { u16::from(levels) + 1 } else { 0 },
    );
    out.push(coding_style);
    out.push(rng.range(0, 4) as u8);
    put_u16(&mut out, layers);
    out.push(u8::from(mct));
    out.push(levels);
    let code_block_width = rng.range(2, 6);
    let code_block_height = rng.range(2, 6);
    out.push(code_block_width as u8 - 2);
    out.push(code_block_height as u8 - 2);
    out.push(rng.range(0, 63) as u8);
    out.push(u8::from(reversible));
    if precincts {
        for _ in 0..=levels {
            out.push((rng.range(1, 7) as u8) | ((rng.range(1, 7) as u8) << 4));
        }
    }

    // QCD: one entry for the LL band and three per decomposition level, with the nominal
    // dynamic range gain of each band.
    let precision = components[0].precision;
    let gains = std::iter::once(0).chain((0..levels).flat_map(|_| [1, 1, 2]));
    put_u16(&mut out, 0xFF5C);
    if reversible {
        put_u16(&mut out, 3 + 1 + 3 * u16::from(levels));
        out.push(guard_bits << 5);
        for gain in gains {
            out.push((precision + gain) << 3);
        }
    } else if rng.chance(30) {
        put_u16(&mut out, 5);
        out.push((guard_bits << 5) | 1);
        put_u16(
            &mut out,
            (u16::from(precision) << 11) | rng.range(0, 2047) as u16,
        );
    } else {
        put_u16(&mut out, 3 + 2 * (1 + 3 * u16::from(levels)));
        out.push((guard_bits << 5) | 2);
        for gain in gains {
            put_u16(
                &mut out,
                (u16::from(precision + gain) << 11) | rng.range(0, 2047) as u16,
            );
        }
    }

    // One tile-part per tile with random packet data.
    let tiles_x = (width - tile_x_offset).div_ceil(tile_width);
    let tiles_y = (height - tile_y_offset).div_ceil(tile_height);
    for tile in 0..tiles_x * tiles_y {
        let len = rng.range(0, 400) as usize;
        let data = rng.bytes(len);
        put_u16(&mut out, 0xFF90);
        put_u16(&mut out, 10);
        put_u16(&mut out, tile as u16);
        put_u32(&mut out, 14 + data.len() as u32);
        out.extend([0, 1]);
        put_u16(&mut out, 0xFF93);
        out.extend(data);
    }

    put_u16(&mut out, 0xFFD9);
    out
}

fn jp2(
    rng: &mut Rng,
    wrapper: Wrapper,
    components: &[Component],
    alpha: bool,
    codestream: &[u8],
) -> Vec<u8> {
    let mut header = Vec::new();

    // ihdr: height, width, components, bit depth, compression type 7, flags.
    let mut ihdr = Vec::new();
    put_u32(&mut ihdr, 1);
    put_u32(&mut ihdr, 1);
    put_u16(&mut ihdr, components.len() as u16);
    ihdr.extend([components[0].precision - 1, 7, 0, 0]);
    header.extend(jp2_box(b"ihdr", &ihdr));

    let enumerated = |value: u32| {
        let mut colr = vec![1, 0, 0];
        put_u32(&mut colr, value);
        colr
    };
    let colr = match wrapper {
        Wrapper::Raw | Wrapper::Plain => None,
        Wrapper::Greyscale | Wrapper::Palette(_) => Some(enumerated(17)),
        Wrapper::Srgb => Some(enumerated(16)),
        Wrapper::Cmyk => Some(enumerated(12)),
        Wrapper::Sycc => Some(enumerated(18)),
        Wrapper::Ycck => Some(enumerated(13)),
        Wrapper::CieLab => {
            let mut colr = enumerated(14);
            // None, some or all of the range and offset fields.
            for _ in 0..rng.range(0, 7) {
                put_u32(&mut colr, rng.range(0, 255));
            }
            Some(colr)
        }
        Wrapper::Icc(signature) => {
            let mut profile = vec![0; 128];
            profile[16..20].copy_from_slice(signature);
            let mut colr = vec![2, 0, 0];
            colr.extend(profile);
            Some(colr)
        }
    };
    header.extend(colr.map(|colr| jp2_box(b"colr", &colr)).unwrap_or_default());

    if let Wrapper::Palette(columns) = wrapper {
        let entries = rng.range(1, 16) as u16;
        let mut pclr = Vec::new();
        put_u16(&mut pclr, entries);
        pclr.push(columns);
        pclr.extend(std::iter::repeat_n(7, columns as usize));
        pclr.extend(rng.bytes(entries as usize * columns as usize));
        header.extend(jp2_box(b"pclr", &pclr));

        let mut cmap = Vec::new();
        for column in 0..columns {
            put_u16(&mut cmap, 0);
            cmap.extend([1, column]);
        }
        header.extend(jp2_box(b"cmap", &cmap));
    }

    if alpha || rng.chance(10) {
        // Channel definitions, sometimes with the colour channels in reverse order.
        let colour = components.len() - usize::from(alpha);
        let reverse = rng.chance(30);
        let mut cdef = Vec::new();
        put_u16(&mut cdef, components.len() as u16);
        for index in 0..components.len() {
            put_u16(&mut cdef, index as u16);
            if index < colour {
                put_u16(&mut cdef, 0);
                let association = if reverse { colour - index } else { index + 1 };
                put_u16(&mut cdef, association as u16);
            } else {
                put_u16(&mut cdef, 1);
                put_u16(&mut cdef, 0);
            }
        }
        header.extend(jp2_box(b"cdef", &cdef));
    }

    let mut out = jp2_box(b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]);
    out.extend(jp2_box(b"ftyp", b"jp2 \0\0\0\0jp2 "));
    out.extend(jp2_box(b"jp2h", &header));
    out.extend(jp2_box(b"jp2c", codestream));
    out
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
