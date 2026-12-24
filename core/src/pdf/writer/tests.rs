use super::types::SystemInfo;
use super::{Chunk, Finish, Name, Pdf, Ref, Settings, Str, TextStr, types::UnicodeCmap};
use crate::data::Data;

#[test]
fn the_xref_offsets_match_the_indirect_headers_and_link_free_objects()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pdf = Pdf::with_settings_and_capacity(Settings { pretty: false }, 0);
    pdf.catalog(Ref::new(4)).pages(Ref::new(1));
    pdf.pages(Ref::new(1)).count(1).kids([Ref::new(3)]);
    pdf.page(Ref::new(3)).parent(Ref::new(1));
    let bytes = pdf.finish();
    let text = std::str::from_utf8(&bytes[15..])?;
    let startxref = text.rsplit_once("startxref\n").ok_or("xref pointer")?.1;
    let offset: usize = startxref.lines().next().ok_or("offset")?.parse()?;
    let xref = std::str::from_utf8(&bytes[offset..])?;
    let mut entries = xref.lines();
    assert_eq!(entries.next(), Some("xref"));
    assert_eq!(entries.next(), Some("0 5"));
    assert_eq!(entries.next(), Some("0000000002 65535 f "));
    for id in 1..=4 {
        let entry = entries.next().ok_or("xref entry")?;
        if id == 2 {
            assert_eq!(entry, "0000000000 00000 f ");
        } else {
            assert!(entry.ends_with(" 00000 n "));
            let offset: usize = entry[..10].parse()?;
            let header = format!("{id} 0 obj\n");
            assert!(bytes[offset..].starts_with(header.as_bytes()));
        }
    }
    Ok(())
}

#[test]
fn remapping_changes_only_reference_tokens_across_two_passes()
-> Result<(), Box<dyn std::error::Error>> {
    let mut original = Chunk::with_settings(Settings { pretty: false });
    let parent = Ref::new(1);
    let stream = Ref::new(2);
    let payload = b"1 0 R\n2 0 obj\nendobj";
    original
        .indirect(parent)
        .dict()
        .pair(Name(b"Content"), stream)
        .pair(Name(b"Label"), Str(b"2 0 R"));
    original.stream(stream, payload);

    let mut combined = Chunk::with_settings(Settings { pretty: false });
    combined.extend(&original.renumber(|id| Ref::new(id.get() + 100)));
    let remapped = combined.renumber(|id| Ref::new(id.get() + 900));
    let text = std::str::from_utf8(remapped.as_bytes())?;
    assert_eq!(
        remapped.refs().map(Ref::get).collect::<Vec<_>>(),
        [1001, 1002]
    );
    assert!(text.contains("/Content 1002 0 R"));
    assert!(text.contains("/Label(2 0 R)"));
    assert!(text.contains("\nstream\n1 0 R\n2 0 obj\nendobj\nendstream"));
    Ok(())
}

#[test]
fn shared_streams_are_written_like_copied_ones() {
    let settings = Settings { pretty: false };
    let payloads: [&'static [u8]; 3] = [b"1 0 R\n2 0 obj\nendobj", b"", b"last"];
    let build = |shared: bool| {
        let mut combined = Chunk::with_settings(settings);
        for (index, payload) in (0..).zip(payloads) {
            let mut chunk = Chunk::with_settings(settings);
            let (parent, stream) = (Ref::new(2 * index + 1), Ref::new(2 * index + 2));
            let data = Data::from(payload);
            let mut object = if shared {
                chunk.shared_stream(stream, &data)
            } else {
                chunk.stream(stream, payload)
            };
            object.pair(Name(b"Parent"), parent);
            object.finish();
            chunk.indirect(parent).dict().pair(Name(b"Content"), stream);
            combined.extend(&chunk);
        }
        combined
    };

    let (copied, shared) = (build(false), build(true));
    let bytes: usize = payloads.iter().map(|payload| payload.len()).sum();
    assert_eq!(shared.len() + bytes, copied.len());
    assert_eq!(shared.file_len(), copied.file_len());
    let renumbered = |chunk: &Chunk| {
        let chunk = chunk.renumber(|id| Ref::new(id.get() + 100));
        let ids: Vec<_> = chunk.refs().map(Ref::get).collect();
        (ids, chunk.as_bytes().to_vec())
    };
    assert_eq!(renumbered(&shared), renumbered(&copied));
}

#[test]
fn an_image_written_from_a_slice_is_in_the_bytes_at_once() {
    let payload = b"image data".as_slice();
    let settings = Settings { pretty: false };
    let contains = |bytes: &[u8]| {
        bytes
            .windows(payload.len() + 8)
            .any(|part| part == b"stream\nimage data\n")
    };

    let mut chunk = Chunk::with_settings(settings);
    chunk.image_xobject(Ref::new(1), payload).finish();
    assert!(contains(chunk.as_bytes()));

    let mut pdf = Pdf::with_settings_and_capacity(settings, 0);
    pdf.image_xobject(Ref::new(2), payload).finish();
    pdf.extend(&chunk);
    pdf.catalog(Ref::new(3)).finish();
    let bytes = pdf.finish();
    let images = bytes.windows(payload.len()).filter(|part| *part == payload);
    assert_eq!(images.count(), 2);
}

#[test]
fn names_strings_and_decimal_tokens_use_valid_pdf_syntax() -> Result<(), Box<dyn std::error::Error>>
{
    let mut chunk = Chunk::with_settings(Settings { pretty: false });
    chunk
        .indirect(Ref::new(1))
        .dict()
        .pair(Name(b"key #/"), Str(b"\\(text)\r"))
        .pair(Name(b"controls"), Str(b"\0a"))
        .pair(Name(b"unicode"), TextStr("A\u{1D11E}"))
        .pair(Name(b"number"), 0.000_000_01_f32);
    let text = std::str::from_utf8(chunk.as_bytes())?;
    assert!(text.contains("/key#20#23#2F(\\\\\\(text\\)\\r)"));
    assert!(text.contains(r"/controls(\000a)"));
    assert!(text.contains("/unicode<FEFF0041D834DD1E>"));
    assert!(text.contains("/number 0.00000001"));
    Ok(())
}

#[test]
fn unicode_cmap_uses_utf16_and_limits_each_mapping_block() -> Result<(), Box<dyn std::error::Error>>
{
    let mut cmap = UnicodeCmap::<u16>::new(
        Name(b"Custom"),
        SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        },
    );
    for glyph in 0..100 {
        cmap.pair_with_multiple(glyph, "ab".chars());
    }
    cmap.pair_with_multiple(0x100, "\u{1D11E}".chars());
    let bytes = cmap.finish().into_vec();
    let text = std::str::from_utf8(&bytes)?;
    assert!(text.contains("<0000> <FFFF>"));
    assert!(text.contains("100 beginbfchar\n<0000> <00610062>"));
    assert!(text.contains("1 beginbfchar\n<0100> <D834DD1E>"));
    Ok(())
}
