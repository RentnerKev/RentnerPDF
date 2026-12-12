//! Differential tests of the in-tree codecs against the upstream crates they are adapted from.
//!
//! `RENTNERPDF_CODEC_CORPUS` lists directories with PDF files, separated by `;`. Every stream
//! whose filter chain ends in `CCITTFaxDecode` or `JBIG2Decode` is decoded with the in-tree
//! codec and with `hayro-ccitt` 0.6.0 or `hayro-jbig2` 0.5.0 with the same settings, and the
//! results must be identical or both decodes must fail. The filter itself also runs on every
//! such stream, so damaged inputs show that it does not panic. Without the variable the test
//! does nothing.

use std::borrow::Cow;
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use crate::interpreter::codec::{ccitt, jbig2};
use crate::interpreter::syntax::Pdf;
use crate::interpreter::syntax::filter::Filter;
use crate::interpreter::syntax::object::dict::keys::{
    COLUMNS, DECODE_PARMS, DP, ENCODED_BYTE_ALIGN, END_OF_BLOCK, END_OF_LINE, F, FILTER, H, HEIGHT,
    JBIG2_GLOBALS, K, ROWS,
};
use crate::interpreter::syntax::object::stream::ImageDecodeParams;
use crate::interpreter::syntax::object::{Array, Dict, Name, Object, Stream};

const CORPUS_VAR: &str = "RENTNERPDF_CODEC_CORPUS";

#[derive(Default)]
struct Tally {
    pdfs: usize,
    unreadable_pdfs: usize,
    streams: usize,
    ccitt_streams: usize,
    jbig2_streams: usize,
    skipped_streams: usize,
    identical: usize,
    both_failed: usize,
    different_errors: Vec<String>,
    mismatches: Vec<String>,
}

impl Tally {
    /// Record the outcome of one stream: both results must be equal, or both must be errors.
    fn record<T: PartialEq, E: Debug, U: Debug>(
        &mut self,
        stream: &str,
        ours: &Result<T, E>,
        upstream: &Result<T, U>,
    ) {
        self.streams += 1;

        match (ours, upstream) {
            (Ok(ours), Ok(upstream)) if ours == upstream => self.identical += 1,
            (Err(ours), Err(upstream)) => {
                self.both_failed += 1;
                let (ours, upstream) = (format!("{ours:?}"), format!("{upstream:?}"));

                if ours != upstream {
                    self.different_errors
                        .push(format!("{stream}: in-tree {ours}, upstream {upstream}"));
                }
            }
            (Ok(_), Ok(_)) => self.mismatches.push(format!("{stream}: different output")),
            (Ok(_), Err(e)) => self
                .mismatches
                .push(format!("{stream}: only upstream failed ({e:?})")),
            (Err(e), Ok(_)) => self
                .mismatches
                .push(format!("{stream}: only the in-tree codec failed ({e:?})")),
        }
    }
}

#[test]
fn codecs_match_upstream() {
    let Ok(dirs) = std::env::var(CORPUS_VAR) else {
        return;
    };

    let mut tally = Tally::default();

    for dir in dirs.split(';').map(str::trim).filter(|dir| !dir.is_empty()) {
        for path in pdf_files(Path::new(dir)) {
            let Ok(data) = std::fs::read(&path) else {
                tally.unreadable_pdfs += 1;
                continue;
            };
            let Ok(pdf) = Pdf::new(data) else {
                tally.unreadable_pdfs += 1;
                continue;
            };
            tally.pdfs += 1;

            for object in pdf.objects() {
                if let Object::Stream(stream) = object {
                    compare_stream(&path, &stream, &mut tally);
                }
            }
        }
    }

    println!(
        "codec differential test: {} PDFs ({} unreadable), {} streams compared ({} CCITT, {} \
         JBIG2), {} identical, {} both failed ({} with different errors), {} skipped, {} mismatches",
        tally.pdfs,
        tally.unreadable_pdfs,
        tally.streams,
        tally.ccitt_streams,
        tally.jbig2_streams,
        tally.identical,
        tally.both_failed,
        tally.different_errors.len(),
        tally.skipped_streams,
        tally.mismatches.len(),
    );

    for difference in &tally.different_errors {
        println!("  both failed: {difference}");
    }

    assert!(
        tally.mismatches.is_empty(),
        "the in-tree codecs differ from upstream:\n{}",
        tally.mismatches.join("\n")
    );
}

fn pdf_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            files.extend(pdf_files(&path));
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            files.push(path);
        }
    }

    files.sort();
    files
}

fn compare_stream(path: &Path, stream: &Stream<'_>, tally: &mut Tally) {
    let chain = filters_and_params(stream.dict());
    let Some(((last, params), preceding)) = chain.split_last() else {
        return;
    };

    if !matches!(last, Filter::CcittFaxDecode | Filter::Jbig2Decode) {
        return;
    }

    let name = format!("{} {:?}", path.display(), stream.obj_id());

    // External stream data is not supported by the filters either.
    let Some(data) = apply_filters(stream, preceding) else {
        tally.skipped_streams += 1;
        return;
    };

    let height = stream
        .dict()
        .get::<u32>(H)
        .or_else(|| stream.dict().get::<u32>(HEIGHT))
        .unwrap_or(0);

    // The filter must not panic on any input, indexed or not.
    for is_indexed in [false, true] {
        let image_params = ImageDecodeParams {
            is_indexed,
            height,
            ..Default::default()
        };
        let _ = last.apply(&data, params, &image_params);
    }

    match last {
        Filter::CcittFaxDecode => {
            tally.ccitt_streams += 1;
            compare_ccitt(&name, &data, params, height, tally);
        }
        _ => {
            tally.jbig2_streams += 1;
            compare_jbig2(&name, &data, params, tally);
        }
    }
}

// The filters of a stream with their parameters, paired like `Stream::decoded_image` does.
fn filters_and_params<'a>(dict: &Dict<'a>) -> Vec<(Filter, Dict<'a>)> {
    let mut chain = Vec::new();

    if let Some(filter) = dict
        .get::<Name<'_>>(F)
        .or_else(|| dict.get::<Name<'_>>(FILTER))
        .and_then(Filter::from_name)
    {
        let params = dict
            .get::<Dict<'_>>(DP)
            .or_else(|| dict.get::<Dict<'_>>(DECODE_PARMS))
            .unwrap_or_default();
        chain.push((filter, params));
    } else if let Some(filters) = dict
        .get::<Array<'_>>(F)
        .or_else(|| dict.get::<Array<'_>>(FILTER))
    {
        let mut params = dict
            .get::<Array<'_>>(DP)
            .or_else(|| dict.get::<Array<'_>>(DECODE_PARMS))
            .map(|a| a.iter::<Object<'_>>());

        for filter in filters.iter::<Name<'_>>().map(Filter::from_name) {
            let params = params
                .as_mut()
                .and_then(|p| p.next())
                .and_then(|p| p.into_dict())
                .unwrap_or_default();

            if let Some(filter) = filter {
                chain.push((filter, params));
            }
        }
    }

    chain
}

fn apply_filters<'a>(stream: &Stream<'a>, filters: &[(Filter, Dict<'a>)]) -> Option<Cow<'a, [u8]>> {
    if matches!(
        stream.dict().get::<Object<'_>>(F),
        Some(Object::String(_) | Object::Dict(_))
    ) {
        return None;
    }

    let mut data = stream.raw_data();

    for (i, (filter, params)) in filters.iter().enumerate() {
        if i == 0 && *filter == Filter::Crypt {
            continue;
        }

        let result = filter
            .apply(&data, params, &ImageDecodeParams::default())
            .ok()?;
        data = Cow::Owned(result.data.into_owned());
    }

    Some(data)
}

/// The decoded rows of both CCITT decoders, as lists of color changes.
#[derive(Default)]
struct Rows(Vec<Vec<u32>>);

impl ccitt::Decoder for Rows {
    fn push_row(&mut self, changes: &[u32]) {
        self.0.push(changes.to_vec());
    }
}

impl hayro_ccitt::Decoder for Rows {
    fn push_row(&mut self, changes: &[u32]) {
        self.0.push(changes.to_vec());
    }
}

fn compare_ccitt(name: &str, data: &[u8], params: &Dict<'_>, height: u32, tally: &mut Tally) {
    // The same settings as the `CCITTFaxDecode` filter. Its output limit stops the in-tree
    // codec only through `Decoder::is_full`, which `Rows` leaves at its default, so both codecs
    // must decode the same rows from every stream.
    let k = params.get::<i32>(K).unwrap_or(0);
    let columns = params.get::<u32>(COLUMNS).unwrap_or(1728);
    let rows = if height > 0 {
        height
    } else {
        params.get::<u32>(ROWS).unwrap_or(0)
    };
    let end_of_block = params.get::<bool>(END_OF_BLOCK).unwrap_or(true);
    let end_of_line = params.get::<bool>(END_OF_LINE).unwrap_or(false);
    let rows_are_byte_aligned = params.get::<bool>(ENCODED_BYTE_ALIGN).unwrap_or(false);

    let settings = ccitt::DecodeSettings {
        columns,
        rows,
        end_of_block,
        end_of_line,
        rows_are_byte_aligned,
        encoding: match k {
            ..0 => ccitt::EncodingMode::Group4,
            0 => ccitt::EncodingMode::Group3_1D,
            _ => ccitt::EncodingMode::Group3_2D,
        },
    };
    let upstream_settings = hayro_ccitt::DecodeSettings {
        columns,
        rows,
        end_of_block,
        end_of_line,
        rows_are_byte_aligned,
        encoding: match k {
            ..0 => hayro_ccitt::EncodingMode::Group4,
            0 => hayro_ccitt::EncodingMode::Group3_1D,
            _ => hayro_ccitt::EncodingMode::Group3_2D,
        },
        strict: false,
        cancel: None,
    };

    let mut ours = Rows::default();
    let ours_result = ccitt::decode(data, &mut ours, &settings);
    let mut upstream = Rows::default();
    let upstream_result = hayro_ccitt::decode(data, &mut upstream, &upstream_settings);

    // The filter keeps the rows decoded before an error, so they must match in any case.
    if ours.0 != upstream.0 {
        tally.streams += 1;
        tally.mismatches.push(format!(
            "{name}: different rows ({} in-tree, {} upstream)",
            ours.0.len(),
            upstream.0.len()
        ));
        return;
    }

    tally.record(name, &ours_result, &upstream_result);
}

/// A decoded JBIG2 page: its size, its 8-bit samples and its rows packed to 1 bit per pixel.
#[derive(PartialEq)]
struct DecodedPage {
    width: u32,
    height: u32,
    samples: Vec<u8>,
    packed: Vec<u8>,
}

fn compare_jbig2(name: &str, data: &[u8], params: &Dict<'_>, tally: &mut Tally) {
    let globals = params
        .get::<Stream<'_>>(JBIG2_GLOBALS)
        .and_then(|g| g.decoded_data().ok());

    let ours = (|| {
        let globals = globals
            .as_deref()
            .map(jbig2::Globals::new)
            .transpose()
            .map_err(|e| format!("{e:?}"))?;
        let page =
            jbig2::Page::new_embedded(data, globals.as_ref()).map_err(|e| format!("{e:?}"))?;
        let bitmap = page.decode().map_err(|e| format!("{e:?}"))?;

        Ok::<_, String>(DecodedPage {
            width: bitmap.width(),
            height: bitmap.height(),
            samples: bitmap.data_u8().map_err(|e| format!("{e:?}"))?,
            packed: pack_rows(bitmap.rows(), bitmap.width()),
        })
    })();

    let upstream = (|| {
        let settings = hayro_jbig2::DecodeSettings::default();
        let globals = globals
            .as_deref()
            .map(|globals| hayro_jbig2::Globals::new(globals, &settings))
            .transpose()
            .map_err(|e| format!("{e:?}"))?;
        let page = hayro_jbig2::Page::new_embedded(data, globals.as_ref(), &settings)
            .map_err(|e| format!("{e:?}"))?;
        let bitmap = page.decode().map_err(|e| format!("{e:?}"))?;

        Ok::<_, String>(DecodedPage {
            width: bitmap.width(),
            height: bitmap.height(),
            samples: bitmap.data_u8().map_err(|e| format!("{e:?}"))?,
            packed: pack_rows(bitmap.rows(), bitmap.width()),
        })
    })();

    tally.record(name, &ours, &upstream);
}

// The rows packed like the `JBIG2Decode` filter packs them, with zero padding bits.
fn pack_rows<'a>(rows: impl Iterator<Item = &'a [u32]>, width: u32) -> Vec<u8> {
    let width = width as usize;
    let row_bytes = width.div_ceil(8);
    let padding_mask = !0_u8 << ((8 - width % 8) % 8);
    let mut packed = Vec::new();

    for row in rows {
        packed.extend(row.iter().flat_map(|w| w.to_be_bytes()).take(row_bytes));

        if let Some(last) = packed.last_mut() {
            *last &= padding_mask;
        }
    }

    packed
}
