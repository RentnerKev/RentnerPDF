//! Page export: the selected pages of a PDF in a new document. The results
//! are opened again with the engine's own reader and with hayro, an
//! independent renderer.
mod common;

#[path = "page_export/merge.rs"]
mod merge;
#[path = "page_export/source.rs"]
mod source;
#[cfg(feature = "viewer")]
#[path = "page_export/viewer.rs"]
mod viewer;

use common::extract::page_lines;
use common::pdf::{flate_stream, pdf_of, stream, write_object};
use common::raster::{Raster, rasterize_page};
use common::{
    contains, corpus_documents, count, documents_engine, engine, engine_options, fixture,
    fixture_input,
};
use hayro::RenderCache;
use rentnerpdf::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use rentnerpdf::pdf::syntax::{Page, Pdf};
use rentnerpdf::{
    CancelToken, Engine, EngineOptions, Error, ErrorCode, Limits, PageExport, PageSelection,
    RenderInput,
};
use source::{Source, form, with_info};

fn try_export(source: &[u8], pages: &[PageSelection]) -> Result<Vec<u8>, Error> {
    engine().export_pages(PageExport::new(source.to_vec(), pages.to_vec()))
}

#[track_caller]
fn export(source: &[u8], pages: &[PageSelection]) -> Vec<u8> {
    try_export(source, pages).expect("exported pages")
}

/// Exports single pages without turning them.
#[track_caller]
fn export_pages(source: &[u8], pages: &[usize]) -> Vec<u8> {
    let pages: Vec<_> = pages.iter().copied().map(PageSelection::page).collect();
    export(source, &pages)
}

#[track_caller]
fn open(pdf: &[u8]) -> Pdf {
    Pdf::new(pdf.to_vec()).expect("the export opens again")
}

#[track_caller]
fn catalog(pdf: &Pdf) -> Dict {
    pdf.xref().get(pdf.xref().root()).expect("catalog")
}

fn owner(page: &Page) -> ObjRef {
    page.raw().owner().expect("indirect page")
}

fn dicts(dict: &Dict, key: &[u8]) -> Vec<Dict> {
    dict.get::<Array>(key)
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn references(dict: &Dict, key: &[u8]) -> Vec<ObjRef> {
    let items = dict.get::<Array>(key).into_iter();
    items
        .flat_map(|items| items.raw_iter())
        .filter_map(|item| match item {
            MaybeRef::Ref(id) => Some(id),
            MaybeRef::NotRef(_) => None,
        })
        .collect()
}

fn annotations(page: &Page) -> Vec<Dict> {
    dicts(page.raw(), b"Annots")
}

fn text(dict: &Dict, key: &[u8]) -> Option<String> {
    match dict.get::<Object>(key)? {
        Object::String(text) | Object::Name(text) => String::from_utf8(text).ok(),
        _ => None,
    }
}

/// The index of the page a destination array leads to.
#[track_caller]
fn target(pdf: &Pdf, destination: &Array) -> usize {
    let Some(MaybeRef::Ref(page)) = destination.raw_iter().next() else {
        panic!("the destination names no page: {destination:?}");
    };
    pdf.pages()
        .iter()
        .position(|candidate| owner(candidate) == page)
        .expect("the destination leads to a page of the document")
}

fn rasters(pdf: &[u8]) -> Vec<Raster> {
    let pages: Vec<_> = (0..open(pdf).pages().len()).collect();
    page_rasters(pdf, &pages)
}

fn page_rasters(pdf: &[u8], pages: &[usize]) -> Vec<Raster> {
    let pdf = hayro::hayro_syntax::Pdf::new(pdf.to_vec()).expect("hayro opens the PDF");
    let cache = RenderCache::new();
    let all = pdf.pages();
    pages
        .iter()
        .map(|&page| rasterize_page(&all[page], &cache, 1.0))
        .collect()
}

/// `raster` turned clockwise by a quarter.
fn turned(raster: &Raster) -> Raster {
    let (width, height) = (raster.height, raster.width);
    let rgb = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| raster.pixel(y, raster.height - 1 - x))
        .collect();
    Raster { width, height, rgb }
}

/// Compares hard-edged content, which turns without other antialiasing.
#[track_caller]
fn assert_same_raster(actual: &Raster, expected: &Raster) {
    let size = |raster: &Raster| (raster.width, raster.height);
    assert_eq!(size(actual), size(expected));
    assert!(actual == expected, "the pages look different");
}

#[test]
fn pages_follow_the_selection_with_their_size_and_rotation() {
    let source = Source::new(&[
        "/MediaBox[0 0 200 100]",
        "/MediaBox[0 0 300 400]/Rotate 90",
        "/MediaBox[-10 -20 290.5 180.25]/CropBox[10 5 110.5 85]",
        "/MediaBox[0 0 50 60]/UserUnit 2",
    ])
    .build();
    let pdf = export(
        &source,
        &[
            PageSelection::page(2).rotated(90),
            PageSelection::range(0, 1).rotated(270),
            PageSelection::page(3),
        ],
    );

    let document = open(&pdf);
    let pages: Vec<_> = document
        .pages()
        .iter()
        .map(|page| (page.rotation(), page.render_dimensions()))
        .collect();
    assert_eq!(
        pages,
        [
            (90, (80.0, 100.5)),
            (270, (100.0, 200.0)),
            // 90 degrees of its own and 270 more.
            (0, (300.0, 400.0)),
            (0, (100.0, 120.0)),
        ]
    );
    // Boxes keep their digits and their origin.
    assert!(contains(
        &pdf,
        "/MediaBox[-10 -20 290.5 180.25]/CropBox[10 5 110.5 85]"
    ));
    let lines: Vec<_> = page_lines(&pdf).into_iter().flatten().collect();
    assert_eq!(lines, ["Page 2", "Page 0", "Page 1", "Page 3"]);
    let tree = catalog(&document).get::<Dict>(b"Pages").expect("page tree");
    assert_eq!(tree.get::<u32>(b"Count"), Some(4));
}

#[test]
fn an_independent_renderer_draws_the_same_pages() {
    let source = Source::new(&[
        "/MediaBox[0 0 200 100]",
        "/MediaBox[0 0 300 400]/CropBox[5 5 105 85]/Rotate 180",
    ])
    .build();
    let before = rasters(&source);
    let after = rasters(&export_pages(&source, &[1, 0]));
    assert_same_raster(&after[0], &before[1]);
    assert_same_raster(&after[1], &before[0]);

    let boxes = Source::boxes().build();
    let mut expected = rasters(&boxes).remove(0);
    for degrees in [90, 180, 270, 360] {
        expected = turned(&expected);
        let pdf = export(&boxes, &[PageSelection::page(0).rotated(degrees)]);
        assert_same_raster(&rasters(&pdf)[0], &expected);
    }
}

#[test]
fn documents_of_the_engine_keep_every_pixel_and_their_text() {
    let engine = documents_engine();
    for document in corpus_documents() {
        // The redraw of letterheads for a standard needs another feature.
        let source = match engine.render(document.input()) {
            Ok(source) => source,
            Err(error) if error.code() == ErrorCode::UnsupportedLetterhead => continue,
            Err(error) => panic!("{}: {error}", document.name),
        };
        let count = open(&source).pages().len();
        let mut pages = vec![count - 1, 0];
        pages.dedup();
        let selection = pages.iter().copied().map(PageSelection::page).collect();
        let pdf = engine
            .export_pages(PageExport::new(source.clone(), selection))
            .unwrap_or_else(|error| panic!("{}: {error}", document.name));
        let before = page_rasters(&source, &pages);
        let after = rasters(&pdf);
        let text = page_lines(&source);
        let exported = page_lines(&pdf);
        assert_eq!(after.len(), pages.len(), "{}", document.name);
        for (position, &page) in pages.iter().enumerate() {
            assert!(
                after[position] == before[position],
                "{}: page {page} looks different",
                document.name
            );
            assert_eq!(exported[position], text[page], "{}", document.name);
        }
    }
}

#[test]
fn content_fonts_and_images_keep_their_encoded_bytes() {
    let (json, assets) = fixture_input("documents/flex-grid");
    let source = documents_engine()
        .render(RenderInput::new(&json).with_assets(assets))
        .expect("rendered source");
    let streams = |pdf: &[u8]| {
        let pdf = open(pdf);
        let mut streams: Vec<(Option<String>, Vec<u8>)> = pdf
            .xref()
            .ids_in_file_order()
            .into_iter()
            .filter_map(|id| pdf.xref().get::<Stream>(id))
            .filter(|stream| !stream.dict().name_eq(b"Type", b"Metadata"))
            .map(|stream| (text(stream.dict(), b"Subtype"), stream.raw_data().to_vec()))
            .collect();
        streams.sort();
        streams
    };
    let expected = streams(&source);
    let has = |kind: Option<&str>| expected.iter().any(|(found, _)| found.as_deref() == kind);
    assert!(
        has(Some("Image")) && has(None),
        "an image, fonts and content"
    );
    let pages: Vec<_> = (0..open(&source).pages().len()).collect();
    assert_eq!(streams(&export_pages(&source, &pages)), expected);
}

#[test]
fn equal_exports_have_equal_bytes() {
    let source = Source::plain(3).build();
    let export = |pages: &[usize]| export_pages(&source, pages);
    assert_eq!(export(&[2, 0]), export(&[2, 0]));
    assert_ne!(export(&[2, 0]), export(&[0, 2]));
}

#[test]
fn links_lead_to_the_new_place_of_their_page() {
    let link = |target: &str| format!("<</Subtype/Link/Rect[10 10 50 30]{target}>>");
    let links = [
        link("/Dest[10 0 R/XYZ 5 60 null]"),
        link("/A<</S/GoTo/D(chapter)>>"),
        link("/Dest/old"),
        link("/A<</S/GoTo/D[3/Fit]>>"),
        // Page 1 stays behind, and the last name is unknown.
        link("/Dest[6 0 R/Fit]"),
        link("/A<</S/GoTo/D(omitted)>>"),
        link("/Dest(missing)"),
        link("/A<</S/URI/URI(page)>>"),
    ]
    .concat();
    let source = Source::plain(4)
        .catalog("/Dests<</old[8 0 R/Fit]>>/Names<</Dests 12 0 R>>")
        .catalog("/URI<</Base(https://example.test/)>>")
        .page(0, &format!("/Annots[{links}]"))
        .object("<</Kids[13 0 R]>>")
        .object(
            "<</Limits[(chapter)(omitted)]\
             /Names[(chapter)<</D[10 0 R/FitH 70]>>(omitted)[6 0 R/Fit]]>>",
        )
        .build();
    let pdf = export_pages(&source, &[3, 2, 0]);

    let document = open(&pdf);
    let page = &document.pages()[2];
    let links = annotations(page);
    let targets: Vec<Option<usize>> = links
        .iter()
        .map(|link| {
            let destination = link
                .get::<Array>(b"Dest")
                .or_else(|| link.get::<Dict>(b"A")?.get::<Array>(b"D"))?;
            Some(target(&document, &destination))
        })
        .collect();
    assert_eq!(targets, [Some(0), Some(0), Some(1), Some(0), None]);
    assert!(contains(&pdf, "/XYZ 5 60 null]") && contains(&pdf, "/FitH 70]"));
    let uri = links[4].get::<Dict>(b"A").expect("web link");
    assert_eq!(text(&uri, b"URI").as_deref(), Some("page"));
    assert!(contains(&pdf, "/Base(https://example.test/)"));
    for link in &links {
        assert_eq!(link.get_ref(b"P"), Some(owner(page)));
    }
}

#[test]
fn actions_do_not_lead_out_of_the_exported_pages() {
    let source = Source::plain(2)
        .page(
            0,
            "/AA<</O<</S/JavaScript/JS(secret script)>>>>/Annots[\
             <</Subtype/Screen/Rect[0 0 9 9]/A<</S/URI/URI(https://example.test)\
             /Next[<</S/GoTo/D[6 0 R/Fit]>><</S/Named/N/NextPage>>]>>>>\
             <</Subtype/Screen/Rect[0 0 9 9]/A<</S/GoTo/D[6 0 R/Fit]>>>>\
             <</Subtype/Text/Rect[0 0 9 9]/Contents(Note)/Popup 8 0 R/IRT 9 0 R>>]",
        )
        .page(1, "/Annots[8 0 R 9 0 R]")
        .object("<</Subtype/Popup/Rect[0 0 9 9]/Contents(secret popup)>>")
        .object("<</Subtype/Text/Rect[0 0 9 9]/Contents(secret note)>>")
        .build();
    let pdf = export_pages(&source, &[0]);

    assert!(!contains(&pdf, "secret"));
    let annotations = annotations(&open(&pdf).pages()[0]);
    assert_eq!(annotations.len(), 3);
    let action = annotations[0].get::<Dict>(b"A").expect("action");
    let next = dicts(&action, b"Next");
    assert_eq!(next.len(), 1);
    assert!(next[0].name_eq(b"S", b"Named"));
    assert!(annotations[1].get::<Dict>(b"A").is_none());
    assert!(annotations[2].get_raw::<Object>(b"Popup").is_none());
    assert!(annotations[2].get_raw::<Object>(b"IRT").is_none());
}

#[test]
fn omitted_pages_leave_nothing_behind() {
    const IMAGE: &str = "/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceGray";
    // All pages share one resource dictionary, as many writers do it.
    let source = Source::new(&["/MediaBox[0 0 200 100]/Resources 12 0 R"; 2])
        .catalog("/Metadata 11 0 R/OpenAction<</S/JavaScript/JS(secret open)>>")
        .catalog("/Names<</EmbeddedFiles<</Names[(secret file)10 0 R]>>>>")
        .catalog("/StructTreeRoot 15 0 R")
        .page(0, "/PieceInfo<</App 11 0 R>>/Thumb 8 0 R/StructParents 0")
        .object(stream(IMAGE, b"secret image"))
        .object(stream(IMAGE, b"secret too"))
        .object("<</Type/Filespec/F(secret.txt)>>")
        .object(stream("", b"secret metadata"))
        .object("<</Font<</F1 3 0 R>>/XObject<</Im0 8 0 R/Im1 9 0 R/Fm0 13 0 R/Fm1 14 0 R>>>>")
        .object(stream("/Subtype/Form/BBox[0 0 9 9]", b"/Im0 Do"))
        .object(stream(
            "/Subtype/Form/BBox[0 0 9 9]/Resources 12 0 R",
            b"/Im1 Do",
        ))
        .object("<</Type/StructTreeRoot/K<</Type/StructElem/Alt(secret tag)/Pg 6 0 R>>>>")
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(!contains(&pdf, "secret"));
    assert_eq!(page_lines(&pdf), [["Page 0"]]);
}

#[test]
fn forms_take_only_their_part_of_shared_resources() {
    let image = |data: &[u8]| stream("/Subtype/Image/Width 1/Height 1", data);
    let source = Source::new(&["/MediaBox[0 0 9 9]/Resources 8 0 R/Contents 9 0 R"])
        .object(image(b"used"))
        .object(image(b"unused"))
        .object("<</XObject<</Im0 6 0 R/Im1 7 0 R/Fm0 10 0 R>>>>")
        .object(stream("", b"/Fm0 Do"))
        .object(stream(
            "/Subtype/Form/BBox[0 0 9 9]/Resources 8 0 R",
            b"/Im0 Do",
        ))
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(contains(&pdf, "\nused") && !contains(&pdf, "unused"));
}

/// A page that draws its resources in every way a name is looked up.
#[test]
fn resources_stay_wherever_the_content_finds_them() {
    let image = |data: &[u8]| stream("/Subtype/Image/Width 1/Height 1", data);
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 100 100]/Resources 5 0 R>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents[4 0 R 99 0 R]>>".to_vec(),
        // A form without resources, a glyph procedure, an escaped name and
        // inline image data with an unbalanced parenthesis before the last one.
        stream(
            "",
            b"/Fm0 Do BT /T3 9 Tf (a) Tj ET /A#42 Do \
              BI /W 1 /H 1 /BPC 8 /CS /G ID (\nEI /Last Do /P0 scn",
        ),
        b"<</XObject<</Fm0 6 0 R/Nested 7 0 R/Glyph 8 0 R/AB 9 0 R/Last 10 0 R/Unused 11 0 R>>\
          /Font<</T3 12 0 R>>/ColorSpace<</DefaultRGB 14 0 R\
          /CsImage[/Indexed/CsBase 0<00>]/CsBase 14 0 R/CsShade 14 0 R/Cs9 14 0 R>>\
          /Pattern<</P0<</PatternType 2/Shading<</ShadingType 2/ColorSpace/CsShade>>>>>>>>"
            .to_vec(),
        stream("/Subtype/Form/BBox[0 0 9 9]", b"/Nested Do"),
        // An image and a pattern that call their color spaces by name.
        stream(
            "/Subtype/Image/Width 1/Height 1/ColorSpace/CsImage",
            b"nested",
        ),
        image(b"glyphs"),
        image(b"escape"),
        image(b"behind"),
        image(b"unused"),
        b"<</Type/Font/Subtype/Type3/FontBBox[0 0 1 1]/FontMatrix[1 0 0 1 0 0]/FirstChar 97\
          /LastChar 97/Widths[1]/Encoding<</Differences[97/FT]>>/CharProcs<</FT 13 0 R>>>>"
            .to_vec(),
        stream("", b"1 0 d0 /Glyph Do"),
        b"[/CalRGB<</WhitePoint[1 1 1]>>]".to_vec(),
    ];
    let pdf = export_pages(&pdf_of(&objects), &[0]);
    for (data, kept) in [
        ("nested", true),
        ("glyphs", true),
        ("escape", true),
        ("behind", true),
        ("unused", false),
    ] {
        assert_eq!(contains(&pdf, data), kept, "{data}");
    }
    let document = open(&pdf);
    let spaces = document.pages()[0].resources()[4].clone();
    let mut spaces: Vec<_> = spaces.keys().map(String::from_utf8_lossy).collect();
    spaces.sort();
    assert_eq!(spaces, ["CsBase", "CsImage", "CsShade", "DefaultRGB"]);
    // The missing content stream leaves no gap.
    let contents = document.pages()[0].raw().get::<Array>(b"Contents");
    assert_eq!(contents.expect("content array").raw_iter().count(), 1);
}

#[test]
fn a_font_of_a_graphics_state_keeps_what_its_glyphs_draw() {
    let image = |data: &[u8]| stream("/Subtype/Image/Width 1/Height 1", data);
    let source = Source::new(&[
        "/MediaBox[0 0 9 9]/Contents 6 0 R/Resources<</ExtGState<</Gs0<</Font[7 0 R 9]>>>>\
         /XObject<</Glyph 9 0 R/Unused 10 0 R>>>>",
    ])
    .object(stream("", b"/Gs0 gs BT (a) Tj ET"))
    .object(
        "<</Type/Font/Subtype/Type3/FontBBox[0 0 1 1]/FontMatrix[1 0 0 1 0 0]/FirstChar 97\
         /LastChar 97/Widths[1]/Encoding<</Differences[97/a]>>/CharProcs<</a 8 0 R>>>>",
    )
    .object(stream("", b"1 0 d0 /Glyph Do"))
    .object(image(b"glyphs"))
    .object(image(b"unused"))
    .build();
    let pdf = export_pages(&source, &[0]);
    assert!(contains(&pdf, "glyphs") && !contains(&pdf, "unused"));
}

#[test]
fn content_that_cannot_be_read_keeps_all_resources() {
    for content in [
        stream("/Filter/FlateDecode", b"damaged"),
        // An image filter leaves nothing to read, whatever comes before it.
        stream("/Filter[/ASCIIHexDecode/DCTDecode]", b"2F41>"),
    ] {
        let source =
            Source::new(&["/MediaBox[0 0 9 9]/Resources<</XObject<</Im0 7 0 R>>>>/Contents 6 0 R"])
                .object(content)
                .object(stream("/Subtype/Image/Width 1/Height 1", b"pixels"))
                .build();
        assert!(contains(&export_pages(&source, &[0]), "pixels"));
    }
}

#[test]
fn form_fields_keep_their_values_and_appearance() {
    let source = form();
    let pdf = export_pages(&source, &[2, 0]);
    assert!(!contains(&pdf, "secret"));

    let document = open(&pdf);
    let form = catalog(&document).get::<Dict>(b"AcroForm").expect("form");
    assert_eq!(text(&form, b"DA").as_deref(), Some("/F1 9 Tf 0 g"));
    assert!(form.get::<Dict>(b"DR").is_some());
    assert!(matches!(
        form.get::<Object>(b"NeedAppearances"),
        Some(Object::Boolean(true))
    ));
    for key in [&b"SigFlags"[..], b"XFA"] {
        assert!(form.get_raw::<Object>(key).is_none());
    }
    let fields = dicts(&form, b"Fields");
    let names: Vec<_> = fields
        .iter()
        .filter_map(|field| text(field, b"T"))
        .collect();
    assert_eq!(names, ["group", "choice", "unsigned"]);

    // Both widgets of the field are retained, below the same parents.
    let group = references(&fields[0], b"Kids");
    assert_eq!(group.len(), 1);
    let name: Dict = document.xref().get(group[0]).expect("field");
    assert_eq!(text(&name, b"V").as_deref(), Some("Sample value"));
    let widgets = references(&name, b"Kids");
    assert_eq!(widgets.len(), 2);
    for (page, left) in document.pages().iter().zip([20.0, 10.0]) {
        let widget = &annotations(page)[0];
        assert_eq!(widget.get_ref(b"Parent"), Some(group[0]));
        assert!(widgets.contains(&widget.owner().expect("indirect widget")));
        let rect = widget.get::<Array>(b"Rect").expect("rectangle");
        assert_eq!(rect.iter::<f64>().next(), Some(left));
        let appearance = widget.get::<Dict>(b"AP").expect("appearances");
        let appearance = appearance.get::<Stream>(b"N").expect("appearance");
        assert!(contains(appearance.raw_data(), "Sample value"));
    }
    assert_eq!(references(&form, b"CO"), group);
    // The selected radio button is on page 1. The group still names it.
    assert_eq!(text(&fields[1], b"V").as_deref(), Some("b"));
    assert_eq!(references(&fields[1], b"Kids").len(), 2);

    let before = rasters(&source);
    let after = rasters(&pdf);
    assert_same_raster(&after[0], &before[2]);
    assert_same_raster(&after[1], &before[0]);
}

#[test]
fn signatures_become_stamps_without_their_signed_data() {
    let pdf = export_pages(&form(), &[0]);
    assert!(!contains(&pdf, "ByteRange") && !contains(&pdf, "DEADBEEF"));
    let annotations = annotations(&open(&pdf).pages()[0]);
    let stamps: Vec<_> = annotations
        .iter()
        .filter(|annotation| annotation.name_eq(b"Subtype", b"Stamp"))
        .collect();
    assert_eq!(stamps.len(), 1);
    assert!(stamps[0].get::<Dict>(b"AP").is_some());
    assert!(stamps[0].get_raw::<Object>(b"FT").is_none());
    assert!(contains(&pdf, "(unsigned)") && !contains(&pdf, "(signed)"));
}

#[test]
fn form_actions_name_only_retained_fields() {
    let button = |action: &str| format!("<</Subtype/Screen/Rect[0 0 9 9]/A<<{action}>>>>");
    let buttons = [
        button("/S/ResetForm/Fields[8 0 R 9 0 R]"),
        button("/S/ResetForm/Fields[9 0 R]"),
        button("/S/ResetForm"),
        button("/S/Hide/T[8 0 R 9 0 R]"),
    ]
    .concat();
    let source = Source::plain(2)
        .catalog("/AcroForm<</Fields[8 0 R 9 0 R]>>")
        .page(0, &format!("/Annots[8 0 R {buttons}]"))
        .page(1, "/Annots[9 0 R]")
        .object("<</Subtype/Widget/FT/Tx/T(kept)/Rect[0 0 9 9]>>")
        .object("<</Subtype/Widget/FT/Tx/T(secret)/Rect[0 0 9 9]>>")
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(!contains(&pdf, "secret"));
    let annotations = annotations(&open(&pdf).pages()[0]);
    let kept = annotations[0].owner().expect("indirect widget");
    let action = |index: usize| annotations[index].get::<Dict>(b"A");
    let reset = action(1).expect("reset of a retained field");
    assert_eq!(references(&reset, b"Fields"), [kept]);
    // Without its field, this one would clear the whole form.
    assert!(action(2).is_none());
    assert!(action(3).is_some_and(|reset| reset.get::<Array>(b"Fields").is_none()));
    assert_eq!(references(&action(4).expect("hide"), b"T"), [kept]);
}

#[test]
fn form_actions_know_the_fields_of_all_exported_pages() {
    let link = |action: &str| format!("<</Subtype/Link/Rect[0 0 9 9]/A<<{action}>>>>");
    let links = [
        // The fields follow on the same page and on the next one.
        link("/S/ResetForm/Fields[10 0 R]"),
        link("/S/ResetForm/Fields[11 0 R]"),
        link("/S/ResetForm/Fields[12 0 R]"),
        // The flag turns a list of fields into one of exceptions.
        link("/S/ResetForm/Fields[12 0 R]/Flags 1"),
        link("/S/SubmitForm/Fields[12 0 R]/Flags 5/F(https://example.test)"),
        link("/S/SubmitForm/Fields[12 0 R]/Flags 4/F(https://example.test)"),
    ]
    .concat();
    let source = Source::plain(3)
        .catalog("/AcroForm<</Fields[10 0 R 11 0 R 12 0 R]>>")
        .page(0, &format!("/Annots[{links} 10 0 R]"))
        .page(1, "/Annots[11 0 R]")
        .page(2, "/Annots[12 0 R]")
        .object("<</Subtype/Widget/FT/Tx/T(same)/Rect[0 0 9 9]>>")
        .object("<</Subtype/Widget/FT/Tx/T(next)/Rect[0 0 9 9]>>")
        .object("<</Subtype/Widget/FT/Tx/T(secret)/Rect[0 0 9 9]>>")
        .build();
    let pdf = export_pages(&source, &[0, 1]);
    assert!(!contains(&pdf, "secret"));
    let document = open(&pdf);
    let [first, second] = [0, 1].map(|page| annotations(&document.pages()[page]));
    let actions: Vec<_> = first.iter().filter_map(|link| link.get(b"A")).collect();
    let [same, next, reset, submit] = actions.as_slice() else {
        panic!("{} actions", actions.len());
    };
    assert_eq!(references(same, b"Fields"), [first[4].owner().unwrap()]);
    assert_eq!(references(next, b"Fields"), [second[0].owner().unwrap()]);
    assert!(reset.name_eq(b"S", b"ResetForm") && references(reset, b"Fields").is_empty());
    assert_eq!(submit.get::<u8>(b"Flags"), Some(5));
}

#[test]
fn indirect_action_names_count_like_direct_ones() {
    let source = Source::plain(2)
        .catalog("/Outlines<</First 9 0 R/Last 9 0 R>>")
        .page(
            0,
            "/Annots[<</Subtype/Link/Rect[0 0 9 9]/A<</S 8 0 R/D[6 0 R/Fit]>>>>\
             <</Subtype 10 0 R/Rect[1 1 9 9]/A<</S 8 0 R/D[4 0 R/Fit]>>>>]",
        )
        .object("/GoTo")
        .object("<</Title(Start)/A<</S 8 0 R/D[4 0 R/Fit]>>>>")
        .object("/Link")
        .build();
    let pdf = export_pages(&source, &[0]);
    let document = open(&pdf);
    let links = annotations(&document.pages()[0]);
    assert_eq!(links.len(), 1);
    let action = links[0].get::<Dict>(b"A").expect("action");
    let destination = action.get::<Array>(b"D").expect("destination");
    assert_eq!(target(&document, &destination), 0);
    assert!(contains(&pdf, "(Start)"));
}

#[test]
fn files_attached_to_a_page_stay_behind() {
    let file = "/Type/Filespec/F(report.txt)/UF(report.txt)/EF<</F 6 0 R>>/RF<</F[(a) 6 0 R]>>";
    let source = Source::plain(1)
        .page(
            0,
            &format!(
                "/Resources<</Font<</F1 3 0 R/EF 3 0 R>>>>/Contents 9 0 R\
                 /Annots[8 0 R 7 0 R<</Subtype/Text/Rect[0 0 9 9]/Contents(Note)>>\
                 <</Subtype/Link/Rect[0 0 9 9]/A<</S/Launch/F<<{file}>>>>>>\
                 <</Subtype/Link/Rect[0 0 9 9]/A<</S/GoToE/T<</R/C/N(report)>>>>>>]"
            ),
        )
        .object(stream("/Type/EmbeddedFile", b"secret file"))
        .object(format!(
            "<</Subtype/FileAttachment/Rect[0 0 9 9]/Contents(secret)/FS<<{file}>>/Popup 8 0 R>>"
        ))
        .object("<</Subtype/Popup/Rect[0 0 9 9]/Parent 7 0 R>>")
        .object(stream("", b"BT /F1 9 Tf (a) Tj /EF 9 Tf (b) Tj ET"))
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(!contains(&pdf, "secret") && !contains(&pdf, "/RF"));
    let document = open(&pdf);
    let [note, launch] = &annotations(&document.pages()[0])[..] else {
        panic!("only the note and the link to a file stay");
    };
    assert!(note.name_eq(b"Subtype", b"Text"));
    let file = launch.get::<Dict>(b"A").and_then(|action| action.get(b"F"));
    assert_eq!(
        text(&file.expect("file"), b"UF").as_deref(),
        Some("report.txt")
    );
    // A font can have the name of that entry.
    let fonts = &document.pages()[0].resources()[5];
    assert!(fonts.get::<Dict>(b"EF").is_some());
}

#[test]
fn scripts_stay_with_their_field_and_not_with_the_document() {
    let script = |name: &str| format!("<</S/JavaScript/JS({name})>>");
    let source = Source::plain(1)
        .catalog("/AcroForm<</Fields[6 0 R]>>")
        .catalog(&format!("/OpenAction{}", script("secret opening")))
        .catalog(&format!(
            "/Names<</JavaScript<</Names[(a){}]>>>>",
            script("secret library")
        ))
        .page(
            0,
            &format!("/Annots[6 0 R]/AA<</O{}>>", script("secret page")),
        )
        .object(format!(
            "<</Subtype/Widget/FT/Tx/T(sum)/Rect[0 0 9 9]/AA<</F{}>>>>",
            script("format the sum")
        ))
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(contains(&pdf, "format the sum") && !contains(&pdf, "secret"));
}

#[test]
fn pages_without_fields_have_no_form() {
    let source = Source::plain(2)
        .catalog("/AcroForm<</Fields[8 0 R]>>")
        .page(1, "/Annots[8 0 R]")
        .object("<</Subtype/Widget/FT/Tx/T(secret)/Rect[0 0 9 9]>>")
        .build();
    let pdf = export_pages(&source, &[0]);
    assert!(!contains(&pdf, "AcroForm") && !contains(&pdf, "secret"));
}

#[test]
fn a_field_the_form_does_not_list_joins_it() {
    let source = Source::plain(1)
        .catalog("/AcroForm<</Fields[]>>")
        .page(0, "/Annots[6 0 R]")
        .object("<</Subtype/Widget/FT/Tx/T(lost)/V(found)/Rect[0 0 9 9]>>")
        .build();
    let document = open(&export_pages(&source, &[0]));
    let form = catalog(&document).get::<Dict>(b"AcroForm").expect("form");
    let fields = dicts(&form, b"Fields");
    assert_eq!(text(&fields[0], b"V").as_deref(), Some("found"));
}

#[test]
fn bookmarks_lead_to_retained_pages_or_stay_as_headings() {
    let source = Source::plain(3)
        .catalog("/Outlines 10 0 R/PageMode/UseOutlines")
        .object("<</Type/Outlines/First 11 0 R/Last 14 0 R/Count 3>>")
        // Page 1 stays behind, the child of its bookmark leads to page 2.
        .object(
            "<</Title(Part)/Parent 10 0 R/Next 13 0 R/Dest[6 0 R/Fit]\
             /First 12 0 R/Last 12 0 R/Count -1>>",
        )
        .object("<</Title(Chapter)/Parent 11 0 R/A<</S/GoTo/D[8 0 R/XYZ 0 50 0]>>/C[1 0 0]/F 2>>")
        .object("<</Title(secret)/Parent 10 0 R/Prev 11 0 R/Next 14 0 R/Dest[6 0 R/Fit]>>")
        // The list ends in a cycle.
        .object("<</Title<FEFF00DC>/Parent 10 0 R/Prev 13 0 R/Next 11 0 R/Dest[4 0 R/Fit]>>")
        .build();
    let pdf = export_pages(&source, &[2, 0]);
    assert!(!contains(&pdf, "secret") && contains(&pdf, "/PageMode/UseOutlines"));

    let document = open(&pdf);
    let outline = catalog(&document)
        .get::<Dict>(b"Outlines")
        .expect("outline");
    assert_eq!(outline.get::<i64>(b"Count"), Some(2));
    let part = outline.get::<Dict>(b"First").expect("first bookmark");
    assert_eq!(text(&part, b"Title").as_deref(), Some("Part"));
    assert!(part.get_raw::<Object>(b"Dest").is_none());
    assert_eq!(part.get::<i64>(b"Count"), Some(-1));
    let chapter = part.get::<Dict>(b"First").expect("child");
    let destination = chapter.get::<Array>(b"Dest").expect("destination");
    assert_eq!(target(&document, &destination), 0);
    assert_eq!(chapter.get::<i64>(b"F"), Some(2));
    let last = part.get::<Dict>(b"Next").expect("last bookmark");
    let destination = last.get::<Array>(b"Dest").expect("destination");
    assert_eq!(target(&document, &destination), 1);
    assert_eq!(last.get_ref(b"Prev"), part.owner());
    assert!(last.get_ref(b"Next").is_none());

    // Without bookmarks, no viewer opens their panel.
    let source = Source::plain(1).catalog("/PageMode/UseOutlines").build();
    assert!(!contains(&export_pages(&source, &[0]), "UseOutlines"));
}

#[test]
fn hidden_layers_stay_hidden() {
    let layered = |group: usize| {
        stream(
            &format!("/Subtype/Form/BBox[0 0 100 100]/OC {group} 0 R"),
            b"1 0 0 rg 0 0 100 100 re f",
        )
    };
    let source = Source::new(&[
        "/MediaBox[0 0 100 100]/Resources<</Font<</F1 3 0 R>>/XObject<</F1 8 0 R>>>>",
        "/MediaBox[0 0 100 100]/Resources<</Font<</F1 3 0 R>>/XObject<</F1 9 0 R>>>>",
    ])
    .catalog("/OCProperties<</OCGs[10 0 R 11 0 R]/D<</BaseState/ON/OFF 12 0 R")
    .catalog("/Order[(Layers)[10 0 R 11 0 R]]")
    .catalog("/AS[<</Event/View/Category[/View]/OCGs[11 0 R 10 0 R]>>]>>>>")
    .object(layered(10))
    .object(layered(11))
    .object("<</Type/OCG/Name(Draft)>>")
    .object("<</Type/OCG/Name(secret layer)>>")
    .object("[10 0 R 11 0 R]")
    .build();
    let pdf = export_pages(&source, &[0]);
    assert!(!contains(&pdf, "secret"));
    let document = open(&pdf);
    let properties = catalog(&document)
        .get::<Dict>(b"OCProperties")
        .expect("layers");
    let layers = references(&properties, b"OCGs");
    assert_eq!(layers.len(), 1);
    let configuration = properties.get::<Dict>(b"D").expect("configuration");
    assert_eq!(references(&configuration, b"OFF"), layers);
    let usage = &dicts(&configuration, b"AS")[0];
    assert_eq!(references(usage, b"OCGs"), layers);
    assert!(contains(&pdf, "/Order[(Layers)["));
    let objects = &document.pages()[0].resources()[3];
    let form = objects.get::<Stream>(b"F1").expect("layered form");
    assert_eq!(form.dict().get_ref(b"OC"), Some(layers[0]));
}

#[test]
fn document_properties_come_along_without_standard_claims() {
    let source = Source::plain(1)
        .catalog("/Lang(de-DE)/PageLayout/TwoColumnLeft/MarkInfo<</Marked true>>")
        .catalog("/ViewerPreferences<</DisplayDocTitle true/PrintPageRange[1 1]>>")
        .catalog("/PageLabels<</Nums[0<</S/r>>]>>")
        .object("<</Title(Report)/GTS_PDFXVersion(PDF/X-4)>>")
        .build();
    let pdf = export_pages(&with_info(&source, 6), &[0]);
    for kept in [
        "/Title(Report)",
        "/Lang(de-DE)",
        "/PageLayout/TwoColumnLeft",
        "/DisplayDocTitle true",
    ] {
        assert!(contains(&pdf, kept), "{kept}");
    }
    for dropped in ["GTS_PDFX", "PrintPageRange", "Marked", "PageLabels"] {
        assert!(!contains(&pdf, dropped), "{dropped}");
    }
}

#[test]
fn the_viewer_fixture_keeps_its_fields() {
    let source = fixture("pdf/viewer-form.pdf");
    let pdf = export_pages(&source, &[0]);
    assert_same_raster(&rasters(&pdf)[0], &rasters(&source)[0]);
    let widgets = |pdf: &[u8]| annotations(&open(pdf).pages()[0]).len();
    assert_eq!(widgets(&pdf), widgets(&source));
}

#[track_caller]
fn assert_refused(source: &[u8], pages: &[PageSelection], code: ErrorCode, message: &str) {
    let error = try_export(source, pages).expect_err("refused export");
    assert_eq!(error.code(), code, "{error}");
    assert!(error.message().contains(message), "{error}");
}

#[test]
fn invalid_selections_and_files_are_refused() {
    let source = Source::plain(2).build();
    let page = PageSelection::page;
    for (pages, message) in [
        (vec![], "at least one page"),
        (vec![page(2)], "has 2 pages"),
        (vec![page(1), page(1)], "more than once"),
    ] {
        assert_refused(&source, &pages, ErrorCode::InvalidPageSelection, message);
    }
    let all = [PageSelection::range(0, 1)];
    let unsupported = ErrorCode::UnsupportedPdf;
    assert_refused(b"GIF89a", &all, unsupported, "not a PDF");
    assert_refused(b"%PDF-1.7\n%%EOF", &all, unsupported, "cannot be read");
    let encrypted = String::from_utf8_lossy(&Source::plain(2).uncompressed().build()).replace(
        "/Root 1 0 R",
        "/Root 1 0 R/Encrypt<</Filter/Standard/V 1/R 2/O()/U()/P -44>>",
    );
    assert_refused(encrypted.as_bytes(), &all, unsupported, "encrypted");
}

#[test]
fn the_engine_limits_apply() {
    let source = Source::plain(3).build();
    let defaults = Limits::default;
    for (limits, name) in [
        (
            Limits {
                max_pages: 2,
                ..defaults()
            },
            "maxPages",
        ),
        (
            Limits {
                max_asset_bytes: 100,
                ..defaults()
            },
            "maxAssetBytes",
        ),
        (
            Limits {
                max_letterhead_parse_bytes: 2000,
                ..defaults()
            },
            "maxLetterheadParseBytes",
        ),
    ] {
        let engine = Engine::new(EngineOptions {
            limits,
            ..engine_options()
        })
        .expect("engine");
        let pages = vec![PageSelection::range(0, 2)];
        let error = engine
            .export_pages(PageExport::new(source.clone(), pages))
            .expect_err("limit");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
        assert!(error.message().contains(name), "{error}");
    }
}

/// Each source reads one large object a thousand times. Looking it up is
/// work even where the value is of no use.
#[test]
fn repeated_lookups_of_a_large_object_count_against_the_limit() {
    const TIMES: usize = 1000;
    let large = format!("({})", "x".repeat(100_000));
    let bookmarks = (0..TIMES).fold(
        Source::plain(1)
            .catalog("/Outlines<</First 7 0 R>>")
            .object(&large),
        |source, index| {
            source.object(format!(
                "<</Title(a)/Dest[4 0 R/Fit]/Count 6 0 R/Next {} 0 R>>",
                8 + index
            ))
        },
    );
    let annotations = Source::plain(1)
        .page(
            0,
            &format!("/Annots[{}]", "<</Subtype 6 0 R>>".repeat(TIMES)),
        )
        .object(&large);
    let filters = Source::new(&[&format!(
        "/MediaBox[0 0 9 9]/Contents[{}]",
        "7 0 R ".repeat(TIMES)
    )])
    .object(&large)
    .object(flate_stream("/DecodeParms<</Columns 6 0 R>>", b"q Q"));
    let stamps: String = (0..TIMES)
        .map(|index| format!("<</Subtype/Stamp/AP<</N {} 0 R>>>>", 8 + index))
        .collect();
    let resources = (0..TIMES).fold(
        Source::plain(1)
            .page(0, &format!("/Annots[{stamps}]"))
            .object(&large)
            .object("<</Font 6 0 R>>"),
        |source, _| source.object(stream("/Subtype/Form/BBox[0 0 9 9]/Resources 7 0 R", b"")),
    );
    let engine = Engine::new(EngineOptions {
        limits: Limits {
            max_letterhead_parse_bytes: 20_000_000,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    for (name, source) in [
        ("bookmarks", bookmarks),
        ("annotations", annotations),
        ("filters", filters),
        ("resources", resources),
    ] {
        let pages = vec![PageSelection::page(0)];
        let result = engine.export_pages(PageExport::new(source.build(), pages));
        let code = result.map_err(|error| error.code()).map(|pdf| pdf.len());
        assert_eq!(code, Err(ErrorCode::LimitExceeded), "{name}");
    }
}

#[test]
fn a_cancelled_export_stops() {
    let token = CancelToken::new();
    token.cancel();
    let export = PageExport::new(Source::plain(1).build(), vec![PageSelection::page(0)]);
    let error = engine()
        .export_pages(export.with_cancel(token))
        .expect_err("cancelled");
    assert_eq!(error.code(), ErrorCode::Aborted);
}

/// A damaged file with cycles wherever one object leads to another.
#[test]
fn cycles_and_unexpected_objects_end() {
    let source = Source::plain(2)
        .catalog("/Outlines 8 0 R/AcroForm<</Fields[9 0 R]>>/Names<</Dests 10 0 R>>")
        .catalog("/OCProperties<</OCGs[11 0 R]/D<</Order[11 0 R]>>>>")
        .page(
            0,
            "/Annots[9 0 R 9 0 R 4 0 R 2 0 R 99 0 R 13 0 R null 7]/Group 14 0 R/VP 4 0 R",
        )
        .object("<</First 8 0 R/Next 8 0 R/Title(Loop)/Dest[4 0 R/Fit]>>")
        .object("<</Subtype/Widget/FT/Tx/Rect[0 0 1 1]/Parent 9 0 R/Kids[9 0 R]/OC 11 0 R>>")
        .object("<</Kids[10 0 R]/Names[(a)(a)]>>")
        .object("<</Type/OCG/Name(Layer)>>")
        .object("[12 0 R 11 0 R]")
        .object("<</Subtype/Link/Rect[0 0 1 1]/Dest(a)>>")
        .object("<</S/Transparency/CS 15 0 R>>")
        .object("[/ICCBased 14 0 R 15 0 R]")
        .build();
    let document = open(&export_pages(&source, &[0]));
    assert_eq!(document.pages().len(), 1);
    assert_eq!(
        catalog(&document)
            .get::<Dict>(b"AcroForm")
            .map(|form| references(&form, b"Fields").len()),
        Some(1)
    );

    // A layer order that contains itself has no end and is refused.
    let endless = Source::plain(1)
        .catalog("/OCProperties<</OCGs[7 0 R]/D<</Order 8 0 R>>>>")
        .page(
            0,
            "/Annots[<</Subtype/Text/Rect[0 0 1 1]/OC 7 0 R/Contents(Note)>>]",
        )
        .object("null")
        .object("<</Type/OCG/Name(Layer)>>")
        .object("[8 0 R]")
        .build();
    assert_refused(
        &endless,
        &[PageSelection::page(0)],
        ErrorCode::LimitExceeded,
        "levels of layers",
    );
}

/// Two hundred images whose bytes are the same part of the file.
#[test]
fn a_small_file_does_not_grow_through_shared_bytes() {
    let images = 5..205_usize;
    let names: String = images
        .clone()
        .map(|id| format!("/X{id} {id} 0 R"))
        .collect();
    let uses: String = images.clone().map(|id| format!("/X{id} Do ")).collect();
    let page = format!(
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]/Contents 4 0 R/Resources<</XObject<<{names}>>>>>>"
    );
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets: Vec<usize> = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        page.into_bytes(),
        stream("", uses.as_bytes()),
    ]
    .iter()
    .enumerate()
    .map(|(index, object)| write_object(&mut pdf, index + 1, object))
    .collect();
    // Every stream runs to the end marker behind the last one.
    let header = "100 0 obj<</Length 000000>>stream\n".len();
    let tail = 4000;
    for id in images.clone() {
        offsets.push(pdf.len());
        let rest = header * (images.end - 1 - id) + tail;
        pdf.extend_from_slice(format!("{id:03} 0 obj<</Length {rest:06}>>stream\n").as_bytes());
    }
    pdf.extend_from_slice(&vec![b'x'; tail]);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    let xref = pdf.len();
    let size = offsets.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in &offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    assert_refused(
        &pdf,
        &[PageSelection::page(0)],
        ErrorCode::LimitExceeded,
        "overlapping streams",
    );
}

/// Streams with a wrong length whose `endstream` is far away or missing. The page draws the
/// last of them.
#[test]
fn many_damaged_streams_stay_within_the_limits() {
    const STREAMS: usize = 4000;
    for (end, drawn) in [("", false), ("\nendstream", true)] {
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 60 40]/Contents {} 0 R>>",
                3 + STREAMS
            ),
        ];
        objects.resize(
            2 + STREAMS,
            "<</Length 3>>\nstream\n0 g 0 0 9 9 re f".to_owned(),
        );
        objects.push(format!(
            "<</Length 9999999>>\nstream\n1 0 0 rg 10 10 40 20 re f{end}"
        ));
        let source = pdf_of(&objects);
        let pdf = export_pages(&source, &[0]);
        assert!(pdf.len() < 2000, "{} bytes", pdf.len());
        assert_eq!(contains(&pdf, "1 0 0 rg 10 10 40 20 re f"), drawn);
    }
}

#[test]
fn exports_can_be_exported_again() {
    let source = Source::plain(2).build();
    let turned = export(&source, &[PageSelection::range(0, 1).rotated(90)]);
    let back = export(
        &turned,
        &[
            PageSelection::page(1).rotated(270),
            PageSelection::page(0).rotated(-90),
        ],
    );
    assert_eq!(page_lines(&back), [["Page 1"], ["Page 0"]]);
    assert!(open(&back).pages().iter().all(|page| page.rotation() == 0));
    assert_eq!(count(&back, "/Type/Catalog"), 1);
}
