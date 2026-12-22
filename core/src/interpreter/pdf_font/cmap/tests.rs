#![allow(clippy::expect_used)]
use super::{BfString, CMap, CMapName, CharacterCollection, CidFamily, WritingMode};
use crate::interpreter::syntax::object::{ObjectIdentifier, Stream};
use crate::interpreter::syntax::pdf::Pdf;

const PREAMBLE: &[u8] = br#"/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo 3 dict dup begin
  /Registry (Adobe) def
  /Ordering (Japan1) def
  /Supplement 0 def
end def
/CMapName /Test def
/WMode 0 def
2 begincodespacerange
<00> <FF>
<0000> <FFFF>
endcodespacerange
"#;

const EPILOGUE: &[u8] = b"\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";

fn parse(data: &[u8]) -> Option<CMap> {
    CMap::parse(data, |_| None)
}

fn with_preamble(body: &[u8]) -> Vec<u8> {
    [PREAMBLE, body, EPILOGUE].concat()
}

fn parse_body(body: &[u8]) -> CMap {
    parse(&with_preamble(body)).expect("valid CMap")
}

fn char(c: char) -> Option<BfString> {
    Some(BfString::Char(c))
}

fn string(s: &str) -> Option<BfString> {
    Some(BfString::String(s.to_string()))
}

/// Resolve `usecmap` names from a list of named CMap files.
fn resolver<'a>(
    files: &'a [(&'a [u8], &'a [u8])],
) -> impl Fn(CMapName<'_>) -> Option<&'a [u8]> + 'a {
    move |name| {
        files
            .iter()
            .find(|(file_name, _)| *file_name == name.as_bytes())
            .map(|(_, data)| *data)
    }
}

#[test]
fn identity_cmaps() {
    for (cmap, writing_mode) in [
        (CMap::identity_h(), WritingMode::Horizontal),
        (CMap::identity_v(), WritingMode::Vertical),
    ] {
        let metadata = cmap.metadata();
        assert_eq!(metadata.writing_mode, Some(writing_mode));
        assert_eq!(
            metadata.character_collection,
            Some(CharacterCollection {
                family: CidFamily::AdobeIdentity,
                supplement: 0,
            })
        );

        assert_eq!(cmap.lookup_cid_code(0x0000, 2), Some(0));
        assert_eq!(cmap.lookup_cid_code(0x1234, 2), Some(0x1234));
        assert_eq!(cmap.lookup_cid_code(0xFFFF, 2), Some(0xFFFF));
        assert_eq!(cmap.lookup_cid_code(0x0041, 1), None);
        assert_eq!(cmap.lookup_cid_code(0x0041, 3), None);
        assert_eq!(cmap.lookup_cid_code(0x0041, 0), None);
        assert_eq!(cmap.lookup_bf_string(0x0041), None);
    }

    assert_eq!(CMapName::from_bytes(b"Identity-H"), CMapName::IdentityH);
    assert_eq!(CMapName::IdentityV.as_bytes(), b"Identity-V");
    assert_eq!(CMapName::from_bytes(b"Foo"), CMapName::Custom(b"Foo"));
}

#[test]
fn metadata() {
    let cmap = parse_body(b"");
    let metadata = cmap.metadata();
    assert_eq!(metadata.writing_mode, Some(WritingMode::Horizontal));
    assert_eq!(
        metadata.character_collection,
        Some(CharacterCollection {
            family: CidFamily::AdobeJapan1,
            supplement: 0,
        })
    );

    let vertical = parse(b"/WMode 1 def").expect("valid CMap");
    assert_eq!(
        vertical.metadata().writing_mode,
        Some(WritingMode::Vertical)
    );

    // A later invalid definition replaces an earlier valid one.
    let invalid = parse(b"/WMode 1 def /WMode 2 def").expect("valid CMap");
    assert_eq!(invalid.metadata().writing_mode, None);

    let minimal = parse(b"1 begincodespacerange <00> <FF> endcodespacerange").expect("valid");
    assert_eq!(minimal.metadata().writing_mode, None);
    assert_eq!(minimal.metadata().character_collection, None);
}

#[test]
fn cid_system_info_variants() {
    // Dictionary syntax, an unknown ordering and a registry written as a name.
    let cmap =
        parse(b"/CIDSystemInfo << /Registry /ABCDEF+SimSun /Ordering (UCS) /Supplement 3 >> def")
            .expect("valid CMap");
    assert_eq!(
        cmap.metadata().character_collection,
        Some(CharacterCollection {
            family: CidFamily::Custom {
                registry: b"ABCDEF+SimSun".to_vec(),
                ordering: b"UCS".to_vec(),
            },
            supplement: 3,
        })
    );

    // Without a supplement the collection is ignored (PDFJS-3323).
    let incomplete =
        parse(b"/CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) >> def").expect("valid");
    assert_eq!(incomplete.metadata().character_collection, None);

    // The value of `/CMapName` is never read as a key.
    let name = parse(
        b"/CIDSystemInfo << /Registry (Adobe) /Ordering (Korea1) /Supplement 1 >> def\n\
          /CMapName /Registry (Other) def",
    )
    .expect("valid CMap");
    assert_eq!(
        name.metadata()
            .character_collection
            .as_ref()
            .map(|cc| &cc.family),
        Some(&CidFamily::AdobeKorea1)
    );

    assert_eq!(
        CidFamily::AdobeCNS1.ucs2_cmap(),
        Some(CMapName::AdobeCns1Ucs2)
    );
    assert_eq!(CidFamily::AdobeIdentity.ucs2_cmap(), None);
}

#[test]
fn codespace_and_cid_ranges() {
    let cmap = parse_body(
        br#"
3 begincidrange
<0000> <00FF> 0
<0100> <01FF> 256
<8140> <817E> 633
endcidrange
2 begincidrange
<00> <7F> 0
<80> <FF> 200
endcidrange
1 begincidchar
<0200> 600
endcidchar
"#,
    );

    assert_eq!(cmap.lookup_cid_code(0x0042, 2), Some(0x42));
    assert_eq!(cmap.lookup_cid_code(0x01FF, 2), Some(511));
    assert_eq!(cmap.lookup_cid_code(0x817E, 2), Some(633 + 62));
    assert_eq!(cmap.lookup_cid_code(0x0200, 2), Some(600));
    assert_eq!(cmap.lookup_cid_code(0x0201, 2), None);
    assert_eq!(cmap.lookup_cid_code(0xFFFF, 2), None);

    assert_eq!(cmap.lookup_cid_code(0x41, 1), Some(0x41));
    assert_eq!(cmap.lookup_cid_code(0xFF, 1), Some(200 + 127));
    assert_eq!(cmap.lookup_cid_code(0x41, 3), None);
    assert_eq!(cmap.lookup_cid_code(0x41, 5), None);
}

#[test]
fn malformed_codespace_invalidates_the_cmap() {
    for ranges in [
        &b"<00> <FFFF>"[..],
        b"<0000000000> <FFFFFFFFFF>",
        b"<> <>",
        b"0 255",
        b"<00>",
    ] {
        let data = [b"1 begincodespacerange ", ranges, b" endcodespacerange"].concat();
        assert!(
            parse(&data).is_none(),
            "{:?}",
            String::from_utf8_lossy(ranges)
        );
    }

    assert!(parse(b"1 begincodespacerange <0000> <FFFF> endcodespacerange").is_some());
}

#[test]
fn notdef_ranges_come_after_cid_ranges() {
    let base = b"1 begincidchar <01> 17 endcidchar";
    let child = b"/Base usecmap\n\
        1 beginnotdefrange <01> <02> 42 endnotdefrange\n\
        1 beginnotdefchar <20> 7 endnotdefchar";
    let files: &[(&[u8], &[u8])] = &[(b"Base", base)];
    let cmap = CMap::parse(child, resolver(files)).expect("valid CMap");

    // The base CMap's CID wins over the child's `.notdef` range.
    assert_eq!(cmap.lookup_cid_code(0x01, 1), Some(17));
    assert_eq!(cmap.lookup_cid_code(0x02, 1), Some(42));
    assert_eq!(cmap.lookup_cid_code(0x20, 1), Some(7));
    assert_eq!(cmap.lookup_cid_code(0x21, 1), None);
}

#[test]
fn bf_chars() {
    let cmap = parse_body(
        br#"
5 beginbfchar
<0041> <0048>
<0042> <00660066>
<0043> <D840DC3E>
<0044> <>
<0045> <410042>
endbfchar
"#,
    );

    assert_eq!(cmap.lookup_bf_string(0x0041), char('H'));
    assert_eq!(cmap.lookup_bf_string(0x0042), string("ff"));
    assert_eq!(cmap.lookup_bf_string(0x0043), char('\u{2003E}'));
    // An empty destination maps nothing but keeps the other entries.
    assert_eq!(cmap.lookup_bf_string(0x0044), None);
    // An odd length makes the first byte a unit of its own.
    assert_eq!(cmap.lookup_bf_string(0x0045), string("AB"));
    assert_eq!(cmap.lookup_bf_string(0x0046), None);
}

#[test]
fn bf_ranges() {
    let cmap = parse_body(
        br#"
4 beginbfrange
<0000> <0004> <0041>
<0010> <0012> [<00660066> <> <0066006C>]
<0020> <0021> <>
<30> <7F> <30>
endbfrange
"#,
    );

    assert_eq!(cmap.lookup_bf_string(0x0000), char('A'));
    assert_eq!(cmap.lookup_bf_string(0x0004), char('E'));
    assert_eq!(cmap.lookup_bf_string(0x0005), None);

    // The array form maps each code to its own string.
    assert_eq!(cmap.lookup_bf_string(0x0010), string("ff"));
    assert_eq!(cmap.lookup_bf_string(0x0011), None);
    assert_eq!(cmap.lookup_bf_string(0x0012), string("fl"));

    assert_eq!(cmap.lookup_bf_string(0x0020), None);
    assert_eq!(cmap.lookup_bf_string(0x0041), char('A'));
}

#[test]
fn bf_range_array_must_match_the_range() {
    for ranges in [
        &b"<01> <02> [<0041>]"[..],
        b"<01> <02> [<0041> <0042> <0043>]",
        b"<01> <02> [<0041> 3]",
        b"<01> <02> /A",
    ] {
        let data = [b"1 beginbfrange ", ranges, b" endbfrange"].concat();
        assert!(
            parse(&data).is_none(),
            "{:?}",
            String::from_utf8_lossy(ranges)
        );
    }

    // An empty array fits a reversed range.
    let reversed = parse(b"1 beginbfrange <02> <01> [] endbfrange").expect("valid CMap");
    assert_eq!(reversed.lookup_bf_string(0x01), None);
}

#[test]
fn surrogate_pairs() {
    let cmap = parse_body(
        br#"
3 beginbfrange
<01> <03> <D840DC3E>
<10> <11> [<D83DDE00> <0041D83DDE01>]
<20> <21> <D800>
endbfrange
1 beginbfchar
<30> <DC00D800>
endbfchar
"#,
    );

    // The low surrogate counts up.
    assert_eq!(cmap.lookup_bf_string(0x01), char('\u{2003E}'));
    assert_eq!(cmap.lookup_bf_string(0x03), char('\u{20040}'));
    assert_eq!(cmap.lookup_bf_string(0x10), char('\u{1F600}'));
    assert_eq!(cmap.lookup_bf_string(0x11), string("A\u{1F601}"));

    // Unpaired surrogates decode to nothing.
    assert_eq!(cmap.lookup_bf_string(0x20), None);
    assert_eq!(cmap.lookup_bf_string(0x21), None);
    assert_eq!(cmap.lookup_bf_string(0x30), None);
}

#[test]
fn bf_range_offsets_stay_in_range() {
    let cmap = parse(
        b"2 beginbfrange\n<00000000> <00020000> <0041>\n<01000000> <01000020> <FFF0>\nendbfrange",
    )
    .expect("valid CMap");

    assert_eq!(cmap.lookup_bf_string(0xFFBE), char('\u{FFFF}'));
    // Offsets above 16 bits and a last unit that would overflow map nothing.
    assert_eq!(cmap.lookup_bf_string(0x0001_0000), None);
    assert_eq!(cmap.lookup_bf_string(0x0100_000F), char('\u{FFFF}'));
    assert_eq!(cmap.lookup_bf_string(0x0100_0010), None);
}

#[test]
fn cid_lookup_falls_back_to_bf_chars() {
    // Some files map text codes with bf chars (pdfjs_bug920426).
    let cmap = parse(b"2 beginbfchar <01> <0041> <02> <00410042> endbfchar").expect("valid");

    assert_eq!(cmap.lookup_cid_code(0x01, 1), Some(0x41));
    assert_eq!(cmap.lookup_cid_code(0x01, 4), Some(0x41));
    assert_eq!(cmap.lookup_cid_code(0x02, 1), None);
}

#[test]
fn usecmap_chains() {
    let base = b"/CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> def\n\
        1 begincidrange <0000> <00FF> 0 endcidrange\n\
        1 beginbfchar <0001> <0042> endbfchar";
    let child = b"/Base usecmap\n\
        1 begincidrange <0040> <007F> 500 endcidrange\n\
        1 beginbfchar <0002> <0043> endbfchar";
    let files: &[(&[u8], &[u8])] = &[(b"Base", base)];
    let cmap = CMap::parse(child, resolver(files)).expect("valid CMap");

    assert_eq!(cmap.lookup_cid_code(0x003F, 2), Some(0x3F));
    assert_eq!(cmap.lookup_cid_code(0x0040, 2), Some(500));
    assert_eq!(cmap.lookup_cid_code(0x0080, 2), Some(0x80));
    assert_eq!(cmap.lookup_cid_code(0x0100, 2), None);
    assert_eq!(cmap.lookup_bf_string(0x0001), char('B'));
    assert_eq!(cmap.lookup_bf_string(0x0002), char('C'));
    // The metadata of the base CMap is not inherited.
    assert_eq!(cmap.metadata().character_collection, None);
}

#[test]
fn usecmap_failures_invalidate_the_cmap() {
    let files: &[(&[u8], &[u8])] = &[(b"Base", b"1 begincidchar <01> 1 endcidchar")];

    // Unresolved, an executable operand, a missing operand and a broken base.
    for data in [
        &b"/Missing usecmap"[..],
        b"Base usecmap",
        b"usecmap",
        b"/Base 1 usecmap",
    ] {
        assert!(CMap::parse(data, resolver(files)).is_none(), "{data:?}");
    }

    let broken: &[(&[u8], &[u8])] = &[(b"Base", b"1 begincidchar <01> endcidchar")];
    assert!(CMap::parse(b"/Base usecmap", resolver(broken)).is_none());

    // The operand is the token before `usecmap` in the main loop, here `/CMapName`.
    let named: &[(&[u8], &[u8])] = &[(b"CMapName", b"1 begincidchar <01> 9 endcidchar")];
    let cmap = CMap::parse(b"/CMapName /Other usecmap", resolver(named)).expect("valid");
    assert_eq!(cmap.lookup_cid_code(0x01, 1), Some(9));
}

#[test]
fn usecmap_depth_is_limited() {
    // `L0` uses `L1`, which uses `L2` and so on; the last one uses nothing.
    let chain = |len: usize| -> Vec<(Vec<u8>, Vec<u8>)> {
        (0..len)
            .map(|level| {
                let name = format!("L{level}").into_bytes();
                let data = if level + 1 < len {
                    format!(
                        "/L{} usecmap 1 begincidchar <{level:02X}> {level} endcidchar",
                        level + 1
                    )
                } else {
                    format!("1 begincidchar <{level:02X}> {level} endcidchar")
                };

                (name, data.into_bytes())
            })
            .collect()
    };
    let parse_chain = |files: &[(Vec<u8>, Vec<u8>)]| {
        let files: Vec<(&[u8], &[u8])> = files
            .iter()
            .map(|(name, data)| (name.as_slice(), data.as_slice()))
            .collect();
        let (_, root) = files[0];
        CMap::parse(root, resolver(&files))
    };

    let deepest = parse_chain(&chain(16)).expect("16 CMaps are allowed");
    assert_eq!(deepest.lookup_cid_code(0x0F, 1), Some(15));
    assert!(parse_chain(&chain(17)).is_none());

    // A CMap that uses itself ends at the limit as well.
    let files: &[(&[u8], &[u8])] = &[(b"Loop", b"/Loop usecmap")];
    assert!(CMap::parse(b"/Loop usecmap", resolver(files)).is_none());
}

#[test]
fn usecmap_reads_are_limited_in_total() {
    // `T0` uses `T1` twice, which uses `T2` twice and so on: 2^16 reads without a limit.
    let names: Vec<Vec<u8>> = (0..16)
        .map(|level| format!("T{level}").into_bytes())
        .collect();
    let data: Vec<Vec<u8>> = (0..16)
        .map(|level| {
            if level + 1 < 16 {
                format!("/T{0} usecmap /T{0} usecmap", level + 1).into_bytes()
            } else {
                b"1 begincidchar <01> 1 endcidchar".to_vec()
            }
        })
        .collect();
    let files: Vec<(&[u8], &[u8])> = names
        .iter()
        .zip(&data)
        .map(|(name, data)| (name.as_slice(), data.as_slice()))
        .collect();
    assert!(CMap::parse(&data[0], resolver(&files)).is_none());

    // A CMap may still use another one several times, as long as the total stays small.
    let base: &[u8] = b"1 begincidchar <01> 1 endcidchar";
    let files: &[(&[u8], &[u8])] = &[(b"Base", base)];
    let repeated = b"/Base usecmap ".repeat(31);
    assert_eq!(
        CMap::parse(&repeated, resolver(files)).and_then(|cmap| cmap.lookup_cid_code(1, 1)),
        Some(1)
    );
    assert!(CMap::parse(&b"/Base usecmap ".repeat(32), resolver(files)).is_none());
}

/// The CMap of the first of `streams`, which are the objects 3, 4 and so on of a PDF. Each has
/// the entries of its dictionary and its data.
fn parse_streams(
    streams: &[(String, String)],
    get_cmap: impl Fn(CMapName<'_>) -> Option<&'static [u8]>,
) -> Option<CMap> {
    let mut pdf = "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
                   2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n"
        .to_owned();
    for (id, (entries, data)) in (3..).zip(streams) {
        pdf.push_str(&format!(
            "{id} 0 obj\n<< /Type /CMap {entries} /Length {} >>\nstream\n{data}\nendstream\nendobj\n",
            data.len()
        ));
    }
    let pdf = Pdf::new(pdf.into_bytes()).expect("valid PDF");
    let stream = pdf
        .xref()
        .get::<Stream<'_>>(ObjectIdentifier::new(3, 0))
        .expect("CMap stream");
    CMap::from_stream(&stream, get_cmap)
}

/// Streams that each use the next one and map their own index, among them `last`, which has
/// the given entries.
fn stream_chain(len: usize, operator: &str, last: &str) -> Vec<(String, String)> {
    (0..len)
        .map(|level| {
            let entries = if level + 1 < len {
                format!("/UseCMap {} 0 R", level + 4)
            } else {
                last.to_owned()
            };
            let data = format!(
                "{operator} 1 begincidchar <{level:02X}> {level} endcidchar \
                 1 beginbfchar <{level:02X}> <{:04X}> endbfchar",
                0x41 + level
            );
            (entries, data)
        })
        .collect()
}

#[test]
fn streams_use_the_cmaps_they_refer_to() {
    let cmap = parse_streams(&stream_chain(3, "", ""), |_| None).expect("valid CMap");
    for level in 0..3_u8 {
        let code = u32::from(level);
        assert_eq!(cmap.lookup_cid_code(code, 1), Some(code));
        assert_eq!(cmap.lookup_bf_string(code), char(char::from(b'A' + level)));
    }
    assert_eq!(cmap.lookup_cid_code(3, 1), None);

    // The operator gives the name of the stream, which defines a CMap of its own.
    let own = "/Base usecmap /WMode 0 def 1 begincidchar <01> 5 endcidchar";
    let base = "/WMode 1 def 2 begincidchar <01> 1 <02> 2 endcidchar";
    let streams = [
        ("/UseCMap 4 0 R".to_owned(), own.to_owned()),
        (String::new(), base.to_owned()),
    ];
    let cmap = parse_streams(&streams, |_| {
        Some(b"2 begincidchar <02> 200 <03> 300 endcidchar")
    })
    .expect("valid CMap");
    // Its own mapping first, then the stream; the CMap of that name is not the base.
    assert_eq!(cmap.lookup_cid_code(1, 1), Some(5));
    assert_eq!(cmap.lookup_cid_code(2, 1), Some(2));
    assert_eq!(cmap.lookup_cid_code(3, 1), None);
    assert_eq!(cmap.metadata().writing_mode, Some(WritingMode::Horizontal));
}

#[test]
fn streams_without_a_usable_base_stand_alone() {
    let own = "1 begincidchar <01> 5 endcidchar";
    let base = "1 begincidchar <02> 2 endcidchar";
    let named = |name: CMapName<'_>| {
        (name.as_bytes() == b"Base").then_some(&b"1 begincidchar <02> 200 endcidchar"[..])
    };
    // A name, other objects, a missing object, a stream that cannot be decoded, a broken CMap
    // and the stream itself.
    for (entries, base_entries, base) in [
        ("/UseCMap /Base", "", base),
        ("/UseCMap 7", "", base),
        ("/UseCMap << /Length 3 >>", "", base),
        ("/UseCMap 2 0 R", "", base),
        ("/UseCMap 9 0 R", "", base),
        ("/UseCMap 4 0 R", "/Filter /DCTDecode", base),
        ("/UseCMap 4 0 R", "", "1 begincidchar <02> endcidchar"),
        ("/UseCMap 3 0 R", "", base),
    ] {
        let streams = |operator: &str| {
            [
                (entries.to_owned(), format!("{operator} {own}")),
                (base_entries.to_owned(), base.to_owned()),
            ]
        };
        let alone = parse_streams(&streams(""), named).expect("valid CMap");
        assert_eq!(alone.lookup_cid_code(1, 1), Some(5), "{entries}");
        assert_eq!(alone.lookup_cid_code(2, 1), None, "{entries}");

        // The name still counts.
        let by_name = parse_streams(&streams("/Base usecmap"), named).expect("valid CMap");
        assert_eq!(by_name.lookup_cid_code(1, 1), Some(5), "{entries}");
        assert_eq!(by_name.lookup_cid_code(2, 1), Some(200), "{entries}");
        assert!(parse_streams(&streams("/Other usecmap"), named).is_none());
    }
}

#[test]
fn stream_chains_end_at_the_limit() {
    let mapped = |streams: &[(String, String)]| {
        let cmap = parse_streams(streams, |_| None).expect("valid CMap");
        (0..64)
            .take_while(|&code| cmap.lookup_cid_code(code, 1) == Some(code))
            .count()
    };
    assert_eq!(mapped(&stream_chain(16, "", "")), 16);
    assert_eq!(mapped(&stream_chain(40, "", "")), 16);
    // The last stream refers to the first one.
    assert_eq!(mapped(&stream_chain(1, "", "/UseCMap 3 0 R")), 1);
    assert_eq!(mapped(&stream_chain(2, "", "/UseCMap 3 0 R")), 2);
    assert_eq!(mapped(&stream_chain(5, "", "/UseCMap 4 0 R")), 5);

    // Bases that are too large in all are left out.
    let mut streams = stream_chain(4, "", "");
    for (_, data) in &mut streams[1..] {
        data.push_str(&" ".repeat(super::MAX_BASE_BYTES / 2 - 100));
    }
    assert_eq!(mapped(&streams), 3);
}

#[test]
fn streams_share_the_limit_of_named_cmaps() {
    // Every stream takes its own unit; the last one can name as many as are left.
    let base: &[u8] = b"1 begincidchar <20> 32 endcidchar";
    let parse = |names: usize| {
        let mut streams = stream_chain(10, "", "");
        streams[9].1.push_str(&" /Base usecmap".repeat(names));
        parse_streams(&streams, |_| Some(base)).expect("valid CMap")
    };
    let cmap = parse(22);
    assert_eq!(cmap.lookup_cid_code(9, 1), Some(9));
    assert_eq!(cmap.lookup_cid_code(0x20, 1), Some(32));
    // One too many makes the last stream invalid, and only that one.
    let cmap = parse(23);
    assert_eq!(cmap.lookup_cid_code(8, 1), Some(8));
    assert_eq!(cmap.lookup_cid_code(9, 1), None);
}

#[test]
fn later_ranges_win_where_ranges_overlap() {
    let cmap = parse_body(
        br#"
2 begincidrange
<0000> <00FF> 1000
<0010> <0010> 7
endcidrange
1 begincidrange
<0020> <0030> 500
endcidrange
1 begincidchar
<0025> 9
endcidchar
2 beginbfrange
<0000> <00FF> <0041>
<0005> <0006> <0061>
endbfrange
1 beginbfchar
<0005> <005A>
endbfchar
"#,
    );

    // Codes only the enclosing range maps are found next to the nested ones.
    assert_eq!(cmap.lookup_cid_code(0x0050, 2), Some(1080));
    assert_eq!(cmap.lookup_cid_code(0x0010, 2), Some(7));
    assert_eq!(cmap.lookup_cid_code(0x0011, 2), Some(1017));
    // The range defined later maps the codes it shares with an earlier one.
    assert_eq!(cmap.lookup_cid_code(0x0021, 2), Some(501));
    assert_eq!(cmap.lookup_cid_code(0x0025, 2), Some(9));
    assert_eq!(cmap.lookup_cid_code(0x0031, 2), Some(1049));

    assert_eq!(cmap.lookup_bf_string(0x0004), char('E'));
    assert_eq!(cmap.lookup_bf_string(0x0005), char('Z'));
    assert_eq!(cmap.lookup_bf_string(0x0006), char('b'));
    assert_eq!(cmap.lookup_bf_string(0x0050), char('\u{0091}'));
}

#[test]
fn inverted_ranges_map_nothing() {
    let cmap = parse_body(
        br#"
2 begincidrange
<0000> <0100> 0
<0080> <0010> 900
endcidrange
1 beginbfrange
<0050> <0040> <0041>
endbfrange
"#,
    );

    assert_eq!(cmap.lookup_cid_code(0x0090, 2), Some(0x90));
    assert_eq!(cmap.lookup_cid_code(0x0080, 2), Some(0x80));
    assert_eq!(cmap.lookup_cid_code(0x0045, 2), Some(0x45));
    assert_eq!(cmap.lookup_bf_string(0x0045), None);
}

#[test]
fn range_index_matches_a_plain_search() {
    // xorshift64, seeded.
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |bound: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        u32::try_from(state % u64::from(bound)).unwrap_or_default()
    };

    for round in 0..200 {
        let mut ranges = super::Ranges::default();
        let count = 1 + next(40);
        for _ in 0..count {
            let first = next(300);
            let last = if next(8) == 0 {
                // Inverted, or reaching the largest code.
                if round % 2 == 0 {
                    first.saturating_sub(1 + next(5))
                } else {
                    u32::MAX
                }
            } else {
                first + next(60)
            };
            ranges.push(super::CidRange {
                start: first,
                end: last,
                cid_start: 0,
            });
        }
        ranges.index();

        for code in (0..400).chain([u32::MAX - 1, u32::MAX]) {
            // The last defined range that contains the code.
            let expected = ranges
                .entries
                .iter()
                .rposition(|range| range.start <= code && code <= range.end);
            let actual = ranges.find(code).map(|found| {
                ranges
                    .entries
                    .iter()
                    .position(|range| std::ptr::eq(range, found))
            });
            assert_eq!(actual, expected.map(Some), "round {round}, code {code}");
        }
    }
}

#[test]
fn malformed_tokens() {
    // Errors in the metadata values are ignored where the value would be read.
    let unterminated = parse(b"1 begincidchar <01> 1 endcidchar /Registry (Adobe").expect("valid");
    assert_eq!(unterminated.lookup_cid_code(0x01, 1), Some(1));
    assert!(parse(b"/Supplement 1e400 def").is_some());
    assert!(parse(b"/Registry ) def").is_none());

    // Everywhere else they invalidate the CMap.
    for data in [
        &b"1e400"[..],
        b"16#10000000000000000",
        b")",
        b"}",
        b"> >",
        b"(unterminated",
        b"{ unterminated",
        b"<41",
        b"1 begincidchar <4G> 1 endcidchar",
        b"1 begincidchar <01> -1 endcidchar",
        b"1 begincidchar <01> 4294967296 endcidchar",
        b"1 begincidchar <01> 1.5 endcidchar",
        b"1 begincidchar <0102030405> 1 endcidchar",
        b"1 begincidrange <01> 1 endcidrange",
        b"1 beginbfchar <01> 65 endbfchar",
        b"1 begincidchar <01> 1",
    ] {
        assert!(parse(data).is_none(), "{:?}", String::from_utf8_lossy(data));
    }

    // Procedures, other strings and unknown operators are skipped.
    let skipped = parse(
        b"/Proc { 1 begincidchar <01> 1 endcidchar } def <~87cURDZ~> (x) [ ] << >> foo\n\
          1 begincidchar <02> 2 endcidchar",
    )
    .expect("valid CMap");
    assert_eq!(skipped.lookup_cid_code(0x01, 1), None);
    assert_eq!(skipped.lookup_cid_code(0x02, 1), Some(2));
}

#[test]
fn malformed_input_does_not_panic() {
    let data = with_preamble(
        br#"
/Base usecmap
2 begincidrange <0000> <00FF> 0 <8140> <817E> 633 endcidrange
1 begincidchar <0200> 600 endcidchar
1 beginnotdefrange <0000> <001F> 1 endnotdefrange
2 beginbfchar <0041> <D840DC3E> <0042> (lit\(eral\)) endbfchar
2 beginbfrange <0050> <0052> [<0041> <~87cURDZ~> <00660066>] <0060> <0070> <FFF0> endbfrange
{ proc (in proc) } pop % comment
"#,
    );
    let files: &[(&[u8], &[u8])] = &[(b"Base", b"1 begincidchar <01> 1 endcidchar")];
    let lookup_all = |cmap: &CMap| {
        for code in [0x00, 0x01, 0x41, 0x42, 0x51, 0x65, 0x0200, 0x8140, u32::MAX] {
            let _ = cmap.lookup_bf_string(code);
            for len in 0..=5 {
                let _ = cmap.lookup_cid_code(code, len);
            }
        }
    };

    for end in 0..=data.len() {
        if let Some(cmap) = CMap::parse(&data[..end], resolver(files)) {
            lookup_all(&cmap);
        }
    }

    let specials = b"()<>[]{}/%\\~ 09-.#e<<>>";
    for position in 0..data.len() {
        for &special in specials {
            let mut mutated = data.clone();
            mutated[position] = special;

            if let Some(cmap) = CMap::parse(&mutated, resolver(files)) {
                lookup_all(&cmap);
            }
        }
    }

    // Deep nesting and huge ranges stay bounded by the data.
    for data in [
        b"{".repeat(100_000),
        b"(".repeat(100_000),
        b"<<".repeat(100_000),
        b"1 beginbfrange <00000000> <FFFFFFFF> [<0041> <0042>] endbfrange".to_vec(),
        b"1 beginbfrange <00000000> <FFFFFFFF> <0041> endbfrange".to_vec(),
    ] {
        if let Some(cmap) = parse(&data) {
            lookup_all(&cmap);
        }
    }
}
