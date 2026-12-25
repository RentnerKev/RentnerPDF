#![allow(clippy::panic)]
//! Differential test against `hayro-cmap` 0.1.2, the parser this module is adapted from.
//!
//! `RENTNERPDF_CMAP_CORPUS` lists directories of PDFs, separated by `;`. The test parses
//! every stream of those PDFs that looks like a CMap with both parsers, as well as
//! truncated and mutated copies, and compares whether they accept it, its metadata and the
//! lookups of its codes. Without the variable it does nothing:
//!
//! `cargo test cmap::differential -- --nocapture`
//!
//! Codes covered by ranges of a list with overlapping or inverted ranges are not
//! compared, only counted: there, Hayro's result depends on its binary search, while
//! [`Ranges`](super::Ranges) lets the range defined last map the code. The unit tests
//! check those lookups against a plain search instead.

use super::{BfString, CMap, CharacterCollection, CidFamily, CodeRange, Ranges, WritingMode};
use crate::interpreter::syntax::Pdf;
use crate::interpreter::syntax::bytes::find_needle;
use crate::interpreter::syntax::object::Object;
use std::collections::{BTreeSet, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const CORPUS_VAR: &str = "RENTNERPDF_CMAP_CORPUS";

/// Streams that contain one of these look like CMaps.
const MARKERS: [&[u8]; 6] = [
    b"begincmap",
    b"usecmap",
    b"begincodespacerange",
    b"begincidrange",
    b"beginbfchar",
    b"beginbfrange",
];

/// The CMap every `usecmap` resolves to in the passes with a base.
const BASE: &[u8] = b"/CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 6 >> def
/WMode 1 def
1 begincodespacerange <0000> <FFFF> endcodespacerange
2 begincidrange <0000> <00FF> 1000 <8140> <817E> 633 endcidrange
1 beginnotdefrange <0100> <01FF> 1 endnotdefrange
1 beginbfchar <0003> <0041> endbfchar
1 beginbfrange <0010> <0020> <0061> endbfrange
";

/// At most this many codes of one codespace range are compared, spread over the range.
const MAX_CODES_PER_RANGE: u64 = 1 << 16;

/// Truncated and mutated copies compared per CMap.
const MUTATIONS: usize = 24;

/// Differences reported per parse before moving on.
const MAX_DIFFERENCES_PER_PARSE: usize = 5;

#[derive(Default)]
struct Stats {
    files: usize,
    unreadable_files: usize,
    streams: usize,
    cmaps: usize,
    original: Pass,
    with_base: Pass,
    mutated: Pass,
    lookups: u64,
    /// Codes not compared because irregular ranges cover them.
    irregular_codes: u64,
    /// Those of them that Hayro maps differently.
    irregular_differences: u64,
    differences: Vec<String>,
}

/// How often both parsers accepted or rejected the CMaps of one pass.
#[derive(Default)]
struct Pass {
    accepted: usize,
    rejected: usize,
}

impl Pass {
    fn record(&mut self, accepted: Option<bool>) {
        match accepted {
            Some(true) => self.accepted += 1,
            Some(false) => self.rejected += 1,
            None => {}
        }
    }
}

impl std::fmt::Display for Pass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} accepted, {} rejected", self.accepted, self.rejected)
    }
}

#[test]
fn matches_hayro_cmap_on_corpus() {
    let Some(dirs) = std::env::var_os(CORPUS_VAR) else {
        return;
    };

    let mut stats = Stats::default();
    let mut seen = HashSet::new();
    let mut cmaps = Vec::new();

    for path in pdf_files(&dirs.to_string_lossy()) {
        stats.files += 1;

        let Some(streams) = cmap_streams(&path) else {
            stats.unreadable_files += 1;
            continue;
        };

        stats.streams += streams.len();
        for stream in streams {
            if seen.insert(stream.clone()) {
                cmaps.push((path.clone(), stream));
            }
        }
    }

    stats.cmaps = cmaps.len();

    for (index, (path, data)) in cmaps.iter().enumerate() {
        let label = format!("{} (CMap {index})", path.display());
        let accepted = compare(&label, data, None, true, &mut stats);
        stats.original.record(accepted);

        if find_needle(data, b"usecmap").is_some() {
            let label = format!("{label} with base");
            let accepted = compare(&label, data, Some(BASE), true, &mut stats);
            stats.with_base.record(accepted);
        }

        for (number, mutated) in mutations(data, index).iter().enumerate() {
            let label = format!("{label} mutation {number}");
            let accepted = compare(&label, mutated, Some(BASE), false, &mut stats);
            stats.mutated.record(accepted);
        }
    }

    eprintln!(
        "CMap differential: {} PDFs ({} unreadable), {} CMap streams, {} unique CMaps\n\
         by both parsers: originals {}; with a usecmap base {}; mutated copies {}\n\
         {} lookups compared, {} differences; {} codes in overlapping or inverted ranges \
         skipped, {} of them mapped differently",
        stats.files,
        stats.unreadable_files,
        stats.streams,
        stats.cmaps,
        stats.original,
        stats.with_base,
        stats.mutated,
        stats.lookups,
        stats.differences.len(),
        stats.irregular_codes,
        stats.irregular_differences,
    );

    assert!(stats.cmaps > 0, "the corpus contains no CMaps");
    assert!(
        stats.differences.is_empty(),
        "{} differences, the first ones:\n{}",
        stats.differences.len(),
        stats.differences[..stats.differences.len().min(20)].join("\n")
    );
}

/// The PDF files of the `;`-separated directories, sorted.
fn pdf_files(dirs: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = dirs
        .split(';')
        .filter(|dir| !dir.trim().is_empty())
        .flat_map(|dir| {
            std::fs::read_dir(dir.trim())
                .unwrap_or_else(|error| panic!("cannot read {dir}: {error}"))
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        })
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        })
        .collect();

    files.sort();
    files
}

/// The decoded streams of a PDF that look like CMaps; `None` if the PDF cannot be read.
fn cmap_streams(path: &Path) -> Option<Vec<Vec<u8>>> {
    let data = std::fs::read(path).ok()?;

    // The PDF reader is not under test here: a file it fails on is only counted.
    catch_unwind(AssertUnwindSafe(|| {
        let pdf = Pdf::new(data).ok()?;
        let streams = pdf
            .objects()
            .into_iter()
            .filter_map(|object| match object {
                Object::Stream(stream) => stream.decoded_data().ok().map(|data| data.into_owned()),
                _ => None,
            })
            .filter(|data| {
                MARKERS
                    .iter()
                    .any(|marker| find_needle(data, marker).is_some())
            })
            .collect();

        Some(streams)
    }))
    .ok()
    .flatten()
}

/// Parse `data` with both parsers, every `usecmap` resolving to `base`, and compare the
/// results. Returns whether both accepted it, or `None` if only one did.
fn compare(
    label: &str,
    data: &[u8],
    base: Option<&[u8]>,
    all_codes: bool,
    stats: &mut Stats,
) -> Option<bool> {
    let ours = CMap::parse(data, |_| base);
    let theirs = hayro_cmap::CMap::parse(data, move |_| base);

    let (ours, theirs) = match (ours, theirs) {
        (Some(ours), Some(theirs)) => (ours, theirs),
        (None, None) => return Some(false),
        (ours, theirs) => {
            stats.differences.push(format!(
                "{label}: accepted by ours: {}, by hayro-cmap: {}",
                ours.is_some(),
                theirs.is_some()
            ));
            return None;
        }
    };

    let mut differences = Vec::new();

    let expected_mode = theirs.metadata().writing_mode.map(writing_mode);
    if ours.metadata().writing_mode != expected_mode {
        differences.push(format!(
            "{label}: writing mode {:?} instead of {expected_mode:?}",
            ours.metadata().writing_mode
        ));
    }

    let expected_collection = theirs
        .metadata()
        .character_collection
        .as_ref()
        .map(collection);
    if ours.metadata().character_collection != expected_collection {
        differences.push(format!(
            "{label}: character collection {:?} instead of {expected_collection:?}",
            ours.metadata().character_collection
        ));
    }

    let irregular = irregular_spans(&ours);
    for code in codes(&ours, &theirs, all_codes) {
        if differences.len() >= MAX_DIFFERENCES_PER_PARSE {
            break;
        }

        let span = irregular.partition_point(|&(_, last)| last < code);
        if irregular.get(span).is_some_and(|&(first, _)| first <= code) {
            stats.irregular_codes += 1;
            let differs = ours.lookup_bf_string(code)
                != theirs.lookup_bf_string(code).map(bf_string)
                || (0..=5).any(|byte_len| {
                    ours.lookup_cid_code(code, byte_len) != theirs.lookup_cid_code(code, byte_len)
                });
            stats.irregular_differences += u64::from(differs);
            continue;
        }

        stats.lookups += 1;
        let expected = theirs.lookup_bf_string(code).map(bf_string);
        let actual = ours.lookup_bf_string(code);
        if actual != expected {
            differences.push(format!(
                "{label}: bf string of {code:#x} is {actual:?} instead of {expected:?}"
            ));
        }

        for byte_len in 0..=5 {
            stats.lookups += 1;
            let expected = theirs.lookup_cid_code(code, byte_len);
            let actual = ours.lookup_cid_code(code, byte_len);
            if actual != expected {
                differences.push(format!(
                    "{label}: CID of {code:#x} ({byte_len} bytes) is {actual:?} instead of \
                     {expected:?}"
                ));
            }
        }
    }

    stats.differences.extend(differences);

    Some(true)
}

/// The codes to look up: all 1- and 2-byte values (only the first 512 for mutated
/// copies), the bounds of every range and their neighbours, and the codespace ranges.
fn codes(ours: &CMap, theirs: &hayro_cmap::CMap, all_codes: bool) -> BTreeSet<u32> {
    let mut codes: BTreeSet<u32> = (0..=if all_codes { 0xFFFF } else { 0x1FF }).collect();

    let mut bounds = Vec::new();
    for cmap in ours.chain() {
        for ranges in cmap
            .cid_ranges
            .by_len
            .iter()
            .chain(&cmap.notdef_ranges.by_len)
        {
            bounds.extend(ranges.entries.iter().map(CodeRange::bounds));
        }

        bounds.extend(cmap.bf_entries.entries.iter().map(CodeRange::bounds));
    }

    for (start, end) in bounds {
        for code in [start, end] {
            codes.extend([code.wrapping_sub(1), code, code.wrapping_add(1)]);
        }

        // The last code of a bf range with a 16-bit offset and the first one without.
        codes.extend([start.wrapping_add(0xFFFF), start.wrapping_add(0x1_0000)]);
    }

    if all_codes {
        let mut cmap = Some(theirs);
        while let Some(current) = cmap {
            for range in current.codespace_ranges() {
                codes.extend(sample(range.low(), range.high()));
            }

            cmap = current.base();
        }
    }

    codes
}

/// The codes, as disjoint spans sorted by code, that the ranges of lists with
/// overlapping or inverted ranges cover, in `cmap` and the CMaps it uses.
fn irregular_spans(cmap: &CMap) -> Vec<(u32, u32)> {
    fn irregular<T: CodeRange>(ranges: &Ranges<T>) -> Option<Vec<(u32, u32)>> {
        let mut bounds: Vec<_> = ranges.entries.iter().map(CodeRange::bounds).collect();
        bounds.sort_unstable();
        let inverted = bounds.iter().any(|&(first, last)| first > last);
        let overlapping = bounds.windows(2).any(|pair| pair[1].0 <= pair[0].1);

        (inverted || overlapping).then_some(bounds)
    }

    let mut spans = Vec::new();
    for cmap in cmap.chain() {
        for ranges in cmap
            .cid_ranges
            .by_len
            .iter()
            .chain(&cmap.notdef_ranges.by_len)
        {
            spans.extend(irregular(ranges).into_iter().flatten());
        }
        spans.extend(irregular(&cmap.bf_entries).into_iter().flatten());
    }

    spans.retain(|&(first, last)| first <= last);
    spans.sort_unstable();

    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (first, last) in spans {
        match merged.last_mut() {
            Some(previous) if first <= previous.1.saturating_add(1) => {
                previous.1 = previous.1.max(last);
            }
            _ => merged.push((first, last)),
        }
    }

    merged
}

/// At most [`MAX_CODES_PER_RANGE`] codes spread evenly over `low..=high`, with `high`.
fn sample(low: u32, high: u32) -> impl Iterator<Item = u32> {
    let count = u64::from(high.saturating_sub(low)) + 1;
    let step = usize::try_from(count.div_ceil(MAX_CODES_PER_RANGE)).unwrap_or(usize::MAX);

    (low..=high).step_by(step).chain([high])
}

/// Truncated copies and copies with one byte replaced, removed or inserted, at
/// pseudo-random positions derived from `seed`.
fn mutations(data: &[u8], seed: usize) -> Vec<Vec<u8>> {
    const SPECIAL: &[u8] = b"()<>[]{}/%\\~ \n09-.#eE+";

    let mut state = (seed as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = |bound: usize| {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound.max(1) as u64) as usize
    };

    (0..MUTATIONS)
        .map(|kind| {
            let mut mutated = data.to_vec();
            let position = next(data.len());
            let special = SPECIAL[next(SPECIAL.len())];

            match kind % 4 {
                0 => mutated.truncate(position),
                1 => {
                    if let Some(byte) = mutated.get_mut(position) {
                        *byte = special;
                    }
                }
                2 => {
                    if position < mutated.len() {
                        mutated.remove(position);
                    }
                }
                _ => mutated.insert(position, special),
            }

            mutated
        })
        .collect()
}

fn bf_string(value: hayro_cmap::BfString) -> BfString {
    match value {
        hayro_cmap::BfString::Char(c) => BfString::Char(c),
        hayro_cmap::BfString::String(s) => BfString::String(s),
    }
}

fn writing_mode(mode: hayro_cmap::WritingMode) -> WritingMode {
    match mode {
        hayro_cmap::WritingMode::Horizontal => WritingMode::Horizontal,
        hayro_cmap::WritingMode::Vertical => WritingMode::Vertical,
    }
}

fn collection(collection: &hayro_cmap::CharacterCollection) -> CharacterCollection {
    let family = match &collection.family {
        hayro_cmap::CidFamily::AdobeJapan1 => CidFamily::AdobeJapan1,
        hayro_cmap::CidFamily::AdobeGB1 => CidFamily::AdobeGB1,
        hayro_cmap::CidFamily::AdobeCNS1 => CidFamily::AdobeCNS1,
        hayro_cmap::CidFamily::AdobeKorea1 => CidFamily::AdobeKorea1,
        hayro_cmap::CidFamily::AdobeIdentity => CidFamily::AdobeIdentity,
        hayro_cmap::CidFamily::Custom { registry, ordering } => CidFamily::Custom {
            registry: registry.clone(),
            ordering: ordering.clone(),
        },
    };

    CharacterCollection {
        family,
        supplement: collection.supplement,
    }
}
