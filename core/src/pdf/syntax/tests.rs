use super::object::{ObjRef, Object, Stream};
use super::{Filter, FilterParams, LoadPdfError, Pdf, decode_filter};

fn object(pdf: &mut Vec<u8>, id: u32, generation: i32, body: &[u8]) -> usize {
    let at = pdf.len();
    pdf.extend_from_slice(format!("{id} {generation} obj\n").as_bytes());
    pdf.extend_from_slice(body);
    pdf.extend_from_slice(b"\nendobj\n");
    at
}

fn table(pdf: &mut Vec<u8>, entries: &[(u32, usize, i32, char)], trailer: &str) -> usize {
    let at = pdf.len();
    pdf.extend_from_slice(b"xref\n");
    for &(number, offset, generation, state) in entries {
        pdf.extend_from_slice(
            format!("{number} 1\n{offset:010} {generation:05} {state} \n").as_bytes(),
        );
    }
    pdf.extend_from_slice(format!("trailer\n<< {trailer} >>\nstartxref\n{at}\n%%EOF\n").as_bytes());
    at
}

fn basic() -> (Vec<u8>, usize) {
    let mut pdf = b"%PDF-1.6\n".to_vec();
    let catalog = object(&mut pdf, 1, 0, b"<< /Type /Catalog /Pages 2 0 R >>");
    let pages = object(
        &mut pdf,
        2,
        0,
        b"<< /Type /Pages /MediaBox [0 0 220 130] /Rotate 90 /Kids [3 0 R] >>",
    );
    let page = object(&mut pdf, 3, 0, b"<< /Type /Page /Contents 4 0 R >>");
    let content = object(&mut pdf, 4, 0, b"<< /Length 3 >>\nstream\nold\nendstream");
    let xref = table(
        &mut pdf,
        &[
            (1, catalog, 0, 'n'),
            (2, pages, 0, 'n'),
            (3, page, 0, 'n'),
            (4, content, 0, 'n'),
        ],
        "/Size 5 /Root 1 0 R",
    );
    (pdf, xref)
}

#[test]
fn incremental_revisions_preserve_generation_and_free_entries() -> Result<(), &'static str> {
    let (mut pdf, previous) = basic();
    let page = object(
        &mut pdf,
        3,
        1,
        br"<< /Type /Page /Contents 5 0 R /Te#78t (A\101\050B\051) >>",
    );
    let content = object(
        &mut pdf,
        5,
        0,
        b"<< /Length 6 0 R >>\nstream\nendstream inside\nendstream",
    );
    let len = object(&mut pdf, 6, 0, b"16");
    let revision = table(
        &mut pdf,
        &[
            (3, page, 1, 'n'),
            (4, 0, 1, 'f'),
            (5, content, 0, 'n'),
            (6, len, 0, 'n'),
        ],
        &format!("/Size 7 /Prev {previous}"),
    );
    // The old page-tree child still names generation 0 and must no longer resolve.
    let old_child = Pdf::new(pdf.clone()).map_err(|_| "updated PDF")?;
    assert!(old_child.pages().is_empty());
    assert!(
        old_child
            .xref()
            .get::<Object>(ObjRef {
                obj_number: 4,
                generation: 0
            })
            .is_none()
    );

    let pages = object(
        &mut pdf,
        2,
        0,
        b"<< /Type /Pages /MediaBox [0 0 220 130] /Rotate 90 /Kids [3 1 R] >>",
    );
    table(
        &mut pdf,
        &[(2, pages, 0, 'n')],
        &format!("/Size 7 /Prev {revision}"),
    );
    let doc = Pdf::new(pdf).map_err(|_| "updated tree")?;
    let page = doc.pages().first().ok_or("replacement page")?;
    assert_eq!(page.render_dimensions(), (130.0, 220.0));
    assert_eq!(page.page_stream(), Some(&b"endstream inside"[..]));
    assert!(matches!(page.raw().get::<Object>(b"Text"), Some(Object::String(s)) if s == b"AA(B)"));
    Ok(())
}

#[test]
fn repair_reads_page_content_without_a_cross_reference_table() -> Result<(), &'static str> {
    let (mut data, start) = basic();
    data.truncate(start);
    let doc = Pdf::new(data).map_err(|_| "repair")?;
    let page = doc.pages().first().ok_or("page")?;
    assert_eq!(page.page_stream(), Some(&b"old"[..]));
    Ok(())
}

#[test]
fn repair_only_probes_the_first_digit_of_an_object_number() -> Result<(), &'static str> {
    let (mut data, start) = basic();
    data.truncate(start);
    // Its trailing digits spell the number of the existing page.
    data.extend_from_slice(b"50000000003 0 obj\n<< /Type /Page /Rotate 180 >>\nendobj\n");

    let work = super::parse_work(&data, 1 << 20).map_err(|_| "preflight")?;
    assert!(matches!(
        super::parse_work(&data, work.bytes - 1),
        Err(super::Refusal::Budget)
    ));
    let doc = Pdf::new(data).map_err(|_| "repair")?;
    let page = doc.pages().first().ok_or("original page")?;
    assert_eq!(page.rotation(), 90);
    assert_eq!(page.page_stream(), Some(&b"old"[..]));
    Ok(())
}

#[test]
fn hybrid_xref_replaces_free_placeholders_with_compressed_members() -> Result<(), &'static str> {
    let (mut data, prev) = basic();
    let member = b"3 0 << /Type /Page /Contents 4 0 R /Rotate 180 >>";
    let container = object(
        &mut data,
        8,
        0,
        &[
            format!(
                "<< /Type /ObjStm /N 1 /First 4 /Length {} >>\nstream\n",
                member.len()
            )
            .as_bytes(),
            member,
            b"\nendstream",
        ]
        .concat(),
    );
    let stream = object(&mut data, 9, 0,
        b"<< /Type /XRef /Size 10 /Index [3 1] /W [2 1 1] /Length 4 >>\nstream\n\x00\x02\x08\x00\nendstream");
    table(
        &mut data,
        &[(3, 0, 0, 'f'), (8, container, 0, 'n'), (9, stream, 0, 'n')],
        &format!("/Root 1 0 R /Size 10 /Prev {prev} /XRefStm {stream}"),
    );
    let work = super::parse_work(&data, 1 << 20).map_err(|_| "preflight")?;
    assert!(matches!(
        super::parse_work(&data, work.bytes - 1),
        Err(super::Refusal::Budget)
    ));
    let doc = Pdf::new(data).map_err(|_| "hybrid xref")?;
    let page = doc.pages().first().ok_or("compressed page")?;
    assert_eq!(page.rotation(), 180);
    assert_eq!(page.page_stream(), Some(&b"old"[..]));
    Ok(())
}

#[test]
fn an_encrypted_incremental_trailer_is_refused() {
    let (mut data, prev) = basic();
    table(
        &mut data,
        &[],
        &format!("/Prev {prev} /Root 1 0 R /Encrypt null /Size 5"),
    );
    assert!(matches!(Pdf::new(data), Err(LoadPdfError::Encrypted)));
}

#[test]
fn data_filters_honor_ascii_groups_lzw_codes_and_predictor_rows() {
    let plain = FilterParams::default();
    assert_eq!(
        decode_filter(b"6 1 6>", Filter::AsciiHex, plain).as_deref(),
        Some(&b"a\x60"[..])
    );
    assert_eq!(
        decode_filter(b"@:E_W~>", Filter::Ascii85, plain).as_deref(),
        Some(&b"abcd"[..])
    );
    assert_eq!(
        decode_filter(&[0, b'A', 254, b'B', 128], Filter::RunLength, plain).as_deref(),
        Some(&b"ABBB"[..])
    );
    let codes = [256u16, u16::from(b'A'), u16::from(b'B'), 258, 260, 257];
    let mut bits = Vec::new();
    for code in codes {
        for bit in (0..9).rev() {
            bits.push((code >> bit) as u8 & 1);
        }
    }
    bits.resize(bits.len().div_ceil(8) * 8, 0);
    let encoded = bits
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bits| bits.iter().fold(0u8, |byte, bit| byte * 2 + bit))
        .collect::<Vec<_>>();
    assert_eq!(
        decode_filter(&encoded, Filter::Lzw, plain).as_deref(),
        Some(&b"ABABABA"[..])
    );

    let png = crate::deflate::encode_zlib(&[1, 3, 4, 2, 7, 9]);
    let params = FilterParams {
        predictor: 15,
        columns: 2,
        ..plain
    };
    assert_eq!(
        decode_filter(&png, Filter::Flate, params).as_deref(),
        Some(&[3, 7, 10, 16][..])
    );
    let tiff = crate::deflate::encode_zlib(&[0b01_01_01_01]);
    let params = FilterParams {
        predictor: 2,
        columns: 4,
        bits: 2,
        ..plain
    };
    assert_eq!(
        decode_filter(&tiff, Filter::Flate, params).as_deref(),
        Some(&[0b01_10_11_00][..])
    );
}

/// The document of [`basic`] and `count` streams with a wrong length and without `endstream`,
/// which only follows them in `tail`.
fn damaged_streams(count: u32, tail: &[u8], with_table: bool) -> Vec<u8> {
    let (mut data, previous) = basic();
    if !with_table {
        data.truncate(previous);
    }
    let mut entries = Vec::new();
    for id in 5..5 + count {
        let at = object(&mut data, id, 0, b"<< /Length 7 >>\nstream\nq Q q Q");
        entries.push((id, at, 0, 'n'));
    }
    data.extend_from_slice(tail);
    if with_table {
        table(
            &mut data,
            &entries,
            &format!("/Size {} /Prev {previous}", 5 + count),
        );
    }
    data
}

#[test]
fn damaged_streams_are_searched_in_linear_time() -> Result<(), &'static str> {
    const COUNT: u32 = 2000;
    for (tail, with_table) in [
        (&b""[..], true),
        // Without a table the reader looks for the objects, and tries to read each stream.
        (b"", false),
        (b" \nendstream\n", true),
    ] {
        let work = |count| {
            let data = damaged_streams(count, tail, with_table);
            super::parse_work(&data, u64::MAX).map(|work| work.bytes)
        };
        let half = work(COUNT / 2).map_err(|_| "half of the streams")?;
        let all = work(COUNT).map_err(|_| "all streams")?;
        assert!(all < half * 21 / 10, "{half} bytes, then {all}");

        let data = damaged_streams(COUNT, tail, with_table);
        let doc = Pdf::new(data).map_err(|_| "damaged PDF")?;
        let page = doc.pages().first().ok_or("page")?;
        assert_eq!(page.page_stream(), Some(&b"old"[..]));
        let ids = doc.xref().ids_in_file_order();
        assert_eq!(ids.len(), 4 + COUNT as usize);
        // Every lookup reads the stream again.
        for _ in 0..3 {
            for &id in &ids[4..] {
                let stream = doc.xref().get::<Stream>(id);
                assert_eq!(stream.is_some(), !tail.is_empty());
                if let Some(stream) = stream {
                    assert!(stream.raw_data().starts_with(b"q Q q Q\nendobj"));
                    assert!(stream.raw_data().ends_with(b"q Q q Q\nendobj"));
                }
            }
        }
        let file = doc.xref().file(doc.data()).ok_or("bytes of the file")?;
        let searched = file.searched();
        assert!(searched <= doc.data().len() + 10, "{searched} bytes");
    }
    Ok(())
}

#[test]
fn stream_bytes_a_page_copies_several_times_are_charged() -> Result<(), &'static str> {
    // The work of a page with 40 streams, their bytes in all and those of the file.
    let measure = |end: &[u8]| {
        let (mut data, previous) = basic();
        let forms: String = (5..45).map(|id| format!("/F{id} {id} 0 R ")).collect();
        let page = format!("<< /Type /Page /Resources << /XObject << {forms} >> >> >>");
        let mut entries = vec![(3, object(&mut data, 3, 0, page.as_bytes()), 0, 'n')];
        for id in 5..45 {
            let stream = [b"<< >>\nstream\n", &[b'q'; 500][..], end].concat();
            entries.push((id, object(&mut data, id, 0, &stream), 0, 'n'));
        }
        data.extend_from_slice(b"\nendstream\n");
        table(
            &mut data,
            &entries,
            &format!("/Size 45 /Prev {previous} /Root 1 0 R"),
        );
        let parse = super::parse_work(&data, u64::MAX).map_err(|_| "parse work")?;
        let doc = Pdf::new(data).map_err(|_| "PDF")?;
        let work =
            super::content_work(&doc, 0, u64::MAX, &parse, true).map_err(|_| "content work")?;
        let copied: usize = doc.xref().ids_in_file_order()[4..]
            .iter()
            .filter_map(|&id| doc.xref().get::<Stream>(id))
            .map(|stream| stream.raw_data().len())
            .sum();
        Ok::<_, &'static str>((work, copied as u64, doc.data().len() as u64))
    };
    let (sound, copied, _) = measure(b"\nendstream")?;
    assert_eq!(copied, 40 * 500);
    let (overlapping, copied, length) = measure(b"")?;
    assert!(copied > 10 * length, "{copied} of {length} bytes");
    assert_eq!(overlapping, sound + copied - length);
    Ok(())
}
