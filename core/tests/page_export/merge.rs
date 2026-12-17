//! Several PDFs in one new document.
use rentnerpdf::pdf::syntax::object::{Array, Dict, MaybeRef, Object, Stream};
use rentnerpdf::{CancelToken, Engine, EngineOptions, Error, ErrorCode, Limits};
use rentnerpdf::{PageSelection, PdfMerge};

use crate::common::extract::page_lines;
use crate::common::pdf::stream;
use crate::common::{
    contains, corpus_documents, count, documents_engine, engine, engine_options, fixture,
};
use crate::source::{Source, form, with_info};
use crate::{
    annotations, assert_same_raster, catalog, dicts, export, open, page_rasters, rasters,
    references, target, text,
};

fn whole(sources: &[&[u8]]) -> PdfMerge {
    let sources = sources.iter().map(|source| source.to_vec());
    sources.fold(PdfMerge::new(), PdfMerge::document)
}

#[track_caller]
fn merge(merge: PdfMerge) -> Vec<u8> {
    engine().merge_pdfs(merge).expect("merged PDF")
}

/// The document that a link or bookmark of `pdf` leads to, as a page index.
fn page_of_link(pdf: &rentnerpdf::pdf::syntax::Pdf, link: &Dict) -> Option<usize> {
    let destination = link
        .get::<Array>(b"Dest")
        .or_else(|| link.get::<Dict>(b"A")?.get::<Array>(b"D"))?;
    Some(target(pdf, &destination))
}

#[test]
fn documents_follow_each_other_with_their_pages() {
    let first = Source::new(&["/MediaBox[0 0 200 100]", "/MediaBox[0 0 300 400]/Rotate 90"]);
    let first = first.build();
    let second = Source::new(&[
        "/MediaBox[0 0 50 60]",
        "/MediaBox[0 0 80 90]/CropBox[10 10 60 40]",
        "/MediaBox[0 0 70 70]",
    ])
    .build();
    let selected = vec![
        PageSelection::page(1).rotated(90),
        PageSelection::range(0, 0),
    ];
    let pdf = merge(
        PdfMerge::new()
            .document(first.clone())
            .pages(second.clone(), selected)
            .document(Source::boxes().build()),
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
            (0, (200.0, 100.0)),
            (90, (400.0, 300.0)),
            (90, (30.0, 50.0)),
            (0, (50.0, 60.0)),
            (0, (200.0, 100.0)),
        ]
    );
    let lines: Vec<_> = page_lines(&pdf).into_iter().flatten().collect();
    assert_eq!(lines, ["Page 0", "Page 1", "Page 1", "Page 0"]);
    let after = rasters(&pdf);
    let before: Vec<_> = [first, second]
        .iter()
        .flat_map(|pdf| rasters(pdf))
        .collect();
    assert_same_raster(&after[0], &before[0]);
    assert_same_raster(&after[1], &before[1]);
    assert_same_raster(&after[3], &before[2]);
    assert_same_raster(&after[4], &rasters(&Source::boxes().build())[0]);
}

/// Letterheads and forms of other programs next to documents of the engine:
/// their resources have the same names and different contents.
#[test]
fn files_of_different_programs_keep_every_pixel_and_their_text() {
    let engine = documents_engine();
    let mut sources: Vec<(String, Vec<u8>)> = [
        "pdf/letterhead.pdf",
        "pdf/viewer-form.pdf",
        "pdf/letterhead-features.pdf",
    ]
    .map(|name| (name.to_owned(), fixture(name)))
    .into();
    for document in corpus_documents() {
        if let Ok(source) = engine.render(document.input()) {
            sources.push((document.name.clone(), source));
        }
    }
    let first_page = |merge: PdfMerge, (_, source): &(String, Vec<u8>)| {
        merge.pages(source.clone(), vec![PageSelection::page(0)])
    };
    let pdf = engine
        .merge_pdfs(sources.iter().fold(PdfMerge::new(), first_page))
        .expect("merged PDF");
    let after = rasters(&pdf);
    let lines = page_lines(&pdf);
    assert_eq!(after.len(), sources.len());
    for (position, (name, source)) in sources.iter().enumerate() {
        let before = page_rasters(source, &[0]);
        assert!(after[position] == before[0], "{name} looks different");
        assert_eq!(lines[position], page_lines(source)[0], "{name}");
    }
}

#[test]
fn one_document_is_merged_like_an_export_of_all_pages() {
    for (source, pages) in [(form(), 3), (Source::plain(2).build(), 2)] {
        let exported = export(&source, &[PageSelection::range(0, pages - 1)]);
        assert_eq!(merge(whole(&[&source])), exported);
    }
    let sources: [&[u8]; 2] = [&form(), &Source::plain(2).build()];
    assert_eq!(merge(whole(&sources)), merge(whole(&sources)));
}

#[test]
fn links_stay_in_their_document() {
    let linked = |name: &str| {
        Source::plain(2)
            .catalog(&format!("/Names<</Dests<</Names[(end)[6 0 R/{name}]]>>>>"))
            .page(
                0,
                "/Annots[<</Subtype/Link/Rect[0 0 9 9]/Dest(end)>>\
                 <</Subtype/Link/Rect[0 0 9 9]/A<</S/GoTo/D[1/Fit]>>>>]",
            )
            .build()
    };
    let [first, second] = ["Fit", "FitB"].map(linked);
    let pdf = merge(whole(&[&first, &second]));
    let document = open(&pdf);
    let links = [0, 2].map(|page| {
        let links = annotations(&document.pages()[page]);
        links
            .iter()
            .map(|link| page_of_link(&document, link))
            .collect::<Vec<_>>()
    });
    assert_eq!(links, [[Some(1); 2], [Some(3); 2]]);
    assert_eq!((count(&pdf, "/Fit]"), count(&pdf, "/FitB]")), (3, 1));
}

#[test]
fn a_file_used_twice_is_one_document_until_a_page_repeats() {
    let source = Source::plain(2)
        .page(
            0,
            "/Annots[<</Subtype/Link/Rect[0 0 9 9]/Dest[6 0 R/Fit]>>]",
        )
        .build();
    let page = |index: usize| vec![PageSelection::page(index)];
    let other = Source::boxes().build();

    // The link leads over the other document.
    let parts = PdfMerge::new()
        .pages(source.clone(), page(0))
        .document(other.clone())
        .pages(source.clone(), page(1));
    let pdf = merge(parts);
    let document = open(&pdf);
    let link = &annotations(&document.pages()[0])[0];
    assert_eq!(page_of_link(&document, link), Some(2));
    let fonts = |pdf: &[u8]| count(pdf, "/BaseFont/Helvetica");
    let single = fonts(&merge(whole(&[&source, &other])));
    assert_eq!(fonts(&pdf), single);

    // A repeated page is a copy whose links lead to the copy.
    let pdf = merge(whole(&[&source, &source]));
    let document = open(&pdf);
    let links = [0, 2].map(|page| annotations(&document.pages()[page]).remove(0));
    assert_eq!(
        links.map(|link| page_of_link(&document, &link)),
        [Some(1), Some(3)]
    );
    let lines: Vec<_> = page_lines(&pdf).into_iter().flatten().collect();
    assert_eq!(lines, ["Page 0", "Page 1", "Page 0", "Page 1"]);
}

#[test]
fn bookmarks_follow_in_the_order_of_the_documents() {
    let outlined = |first: &str, last: &str| {
        Source::plain(2)
            .catalog("/Outlines 8 0 R")
            .object("<</First 9 0 R/Last 11 0 R/Count 3>>")
            .object(format!(
                "<</Title({first})/Dest[4 0 R/Fit]/Next 11 0 R/First 10 0 R/Last 10 0 R/Count 1>>"
            ))
            .object("<</Title(Child)/Dest[6 0 R/Fit]>>")
            .object(format!("<</Title({last})/Dest[6 0 R/Fit]/Prev 9 0 R>>"))
            .build()
    };
    let plain = Source::plain(1).build();
    let pdf = merge(whole(&[
        &outlined("One", "Two"),
        &plain,
        &outlined("Three", "Four"),
    ]));
    let document = open(&pdf);
    let outline = catalog(&document)
        .get::<Dict>(b"Outlines")
        .expect("outline");
    assert_eq!(outline.get::<i64>(b"Count"), Some(6));
    let mut found = Vec::new();
    let mut next = outline.get::<Dict>(b"First");
    let mut previous = None;
    while let Some(bookmark) = next {
        assert_eq!(bookmark.get_ref(b"Prev"), previous);
        assert_eq!(bookmark.get_ref(b"Parent"), outline.owner());
        found.push((
            text(&bookmark, b"Title").expect("title"),
            page_of_link(&document, &bookmark),
        ));
        previous = bookmark.owner();
        next = bookmark.get::<Dict>(b"Next");
    }
    assert_eq!(outline.get_ref(b"Last"), previous);
    let expected = [("One", 0), ("Two", 1), ("Three", 3), ("Four", 4)];
    assert_eq!(
        found,
        expected.map(|(title, page)| (title.to_owned(), Some(page)))
    );
}

/// A form with the field `name`, whose font has its own meaning of `F1`.
fn named_form(value: &str, font: &str, entries: &str) -> Vec<u8> {
    Source::plain(1)
        .catalog(&format!(
            "/AcroForm<</Fields[6 0 R 7 0 R]/DA(/F1 9 Tf 0 g)/Q 2{entries}\
             /DR<</Font<</F1 8 0 R>>/ProcSet[/PDF]>>>>"
        ))
        .page(0, "/Annots[6 0 R 7 0 R]")
        .object(format!(
            "<</Subtype/Widget/FT/Tx/T(name)/V({value})/Rect[0 0 60 20]>>"
        ))
        .object(format!(
            "<</Subtype/Widget/FT/Tx/T({value})/DA(0 g /F1 12 Tf)/Q 1/Rect[0 30 60 50]>>"
        ))
        .object(format!("<</Type/Font/Subtype/Type1/BaseFont/{font}>>"))
        .build()
}

#[test]
fn fields_with_the_same_name_keep_their_own_values() {
    let sources = [
        named_form("first", "Courier", ""),
        named_form("second", "Times-Roman", "/NeedAppearances true"),
        Source::plain(1).build(),
        named_form("name_2", "Symbol", ""),
    ];
    let pdf = merge(whole(&sources.each_ref().map(Vec::as_slice)));
    let document = open(&pdf);
    let form = catalog(&document).get::<Dict>(b"AcroForm").expect("form");
    let fields: Vec<_> = dicts(&form, b"Fields")
        .iter()
        .map(|field| {
            let entry = |key: &[u8]| text(field, key).unwrap_or_default();
            let alignment = field.get::<i64>(b"Q");
            (entry(b"T"), entry(b"V"), entry(b"DA"), alignment)
        })
        .collect();
    let expected = [
        // The defaults of a form go to the fields that have none.
        ("name", "first", "/F1 9 Tf 0 g", 2),
        ("first", "", "0 g /F1 12 Tf", 1),
        ("name_3", "second", "/F1_2 9 Tf 0 g", 2),
        ("second", "", "0 g /F1_2 12 Tf", 1),
        // The last document has a field called `name_2` itself.
        ("name_4", "name_2", "/F1_3 9 Tf 0 g", 2),
        ("name_2", "", "0 g /F1_3 12 Tf", 1),
    ]
    .map(|(name, value, appearance, alignment)| {
        (
            name.to_owned(),
            value.to_owned(),
            appearance.to_owned(),
            Some(alignment),
        )
    });
    assert_eq!(fields, expected);
    assert!(form.get_raw::<Object>(b"DA").is_none() && form.get_raw::<Object>(b"Q").is_none());
    assert!(matches!(
        form.get::<Object>(b"NeedAppearances"),
        Some(Object::Boolean(true))
    ));
    let resources = form.get::<Dict>(b"DR").expect("resources");
    let fonts = resources.get::<Dict>(b"Font").expect("fonts");
    let fonts = [b"F1".as_slice(), b"F1_2", b"F1_3"].map(|name| {
        let font = fonts.get::<Dict>(name).expect("font");
        text(&font, b"BaseFont").expect("name")
    });
    assert_eq!(fonts, ["Courier", "Times-Roman", "Symbol"]);
}

#[test]
fn a_single_form_keeps_its_defaults() {
    let source = named_form("only", "Courier", "");
    let pdf = merge(whole(&[&Source::plain(1).build(), &source]));
    let form = catalog(&open(&pdf)).get::<Dict>(b"AcroForm").expect("form");
    assert_eq!(text(&form, b"DA").as_deref(), Some("/F1 9 Tf 0 g"));
    assert_eq!(form.get::<i64>(b"Q"), Some(2));
    assert_eq!(count(&pdf, "/T(name)"), 1);
}

#[test]
fn field_trees_calculations_and_signatures_stay_together() {
    let source = form();
    let pdf = merge(whole(&[&source, &source]));
    let document = open(&pdf);
    let form = catalog(&document).get::<Dict>(b"AcroForm").expect("form");
    let fields = dicts(&form, b"Fields");
    let names: Vec<_> = fields
        .iter()
        .filter_map(|field| text(field, b"T"))
        .collect();
    assert_eq!(
        names,
        [
            "group",
            "choice",
            "unsigned",
            "group_2",
            "choice_2",
            "unsigned_2"
        ]
    );
    // Children keep their names: the parents make them unique.
    for group in [&fields[0], &fields[3]] {
        let children = dicts(group, b"Kids");
        let children: Vec<_> = children.iter().filter_map(|kid| text(kid, b"T")).collect();
        assert_eq!(children, ["name", "note"]);
    }
    assert_eq!(references(&form, b"CO").len(), 4);
    assert!(!contains(&pdf, "ByteRange") && !contains(&pdf, "secret xfa"));
    for page in [0, 3] {
        let annotations = annotations(&document.pages()[page]);
        let stamps = annotations
            .iter()
            .filter(|annotation| annotation.name_eq(b"Subtype", b"Stamp"));
        assert_eq!(stamps.count(), 1);
    }
}

#[test]
fn form_actions_apply_to_their_own_document() {
    let button = |action: &str| format!("<</Subtype/Screen/Rect[0 0 9 9]/A<<{action}>>>>");
    let actions = [
        button("/S/ResetForm"),
        button("/S/ResetForm/Fields[6 0 R]/Flags 1"),
        button("/S/SubmitForm/F(https://example.test)/Fields[(name.first)(other)]/Flags 4"),
        button("/S/Hide/T(name)"),
        button("/S/Hide/T[(name)(other) 7 0 R]"),
        // These would send the whole file or the fields of another document.
        button("/S/SubmitForm/F(https://example.test)/Flags 256"),
        button("/S/ResetForm/Fields[(other)]"),
    ]
    .concat();
    let source = Source::plain(1)
        .catalog("/AcroForm<</Fields[6 0 R 7 0 R]>>")
        .page(0, &format!("/Annots[6 0 R 7 0 R {actions}]"))
        .object("<</Subtype/Widget/FT/Tx/T(name)/Rect[0 0 9 9]>>")
        .object("<</Subtype/Widget/FT/Tx/T(city)/Rect[0 0 9 9]>>")
        .build();
    let other = Source::plain(1)
        .catalog("/AcroForm<</Fields[6 0 R 7 0 R]>>")
        .page(0, "/Annots[6 0 R 7 0 R]")
        .object("<</Subtype/Widget/FT/Tx/T(name)/Rect[0 0 9 9]>>")
        .object("<</Subtype/Widget/FT/Tx/T(other)/Rect[0 0 9 9]>>")
        .build();
    let pdf = merge(whole(&[&other, &source]));
    let document = open(&pdf);
    let widgets = |page: usize| {
        let list = annotations(&document.pages()[page]).into_iter().take(2);
        list.map(|widget| widget.owner().expect("indirect widget"))
            .collect::<Vec<_>>()
    };
    let (others, own) = (widgets(0), widgets(1));
    let annotations = annotations(&document.pages()[1]);
    let actions: Vec<_> = annotations[2..]
        .iter()
        .map(|button| button.get::<Dict>(b"A"))
        .collect();
    let action = |index: usize| actions[index].as_ref().expect("action");
    let names = |action: &Dict, key: &[u8]| {
        let items = action.get::<Array>(key).expect("list").raw_iter();
        items
            .filter_map(|item| match item {
                MaybeRef::NotRef(Object::String(name)) => String::from_utf8(name).ok(),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    // No list means the fields of the document, not of the new file.
    assert_eq!(references(action(0), b"Fields"), own);
    // All but the first one, and none of the other document.
    let exceptions = [&own[..1], &others].concat();
    assert_eq!(references(action(1), b"Fields"), exceptions);
    assert_eq!(action(1).get::<i64>(b"Flags"), Some(1));
    assert_eq!(names(action(2), b"Fields"), ["name_2.first"]);
    assert_eq!(text(action(3), b"T").as_deref(), Some("name_2"));
    assert_eq!(names(action(4), b"T"), ["name_2"]);
    assert_eq!(references(action(4), b"T"), own[1..]);
    assert!(actions[5].is_none() && actions[6].is_none());
}

#[test]
fn layers_keep_the_visibility_of_their_document() {
    let layered = |configuration: &str| {
        let layer = |group: usize, x: usize| {
            stream(
                &format!("/Subtype/Form/BBox[0 0 100 100]/OC {group} 0 R"),
                format!("1 0 0 rg {x} 0 40 100 re f").as_bytes(),
            )
        };
        Source::new(&["/MediaBox[0 0 100 100]/Contents 6 0 R/Resources\
             <</XObject<</A 7 0 R/B 8 0 R>>>>"])
        .catalog(&format!(
            "/OCProperties<</OCGs[9 0 R 10 0 R]/D<<{configuration}/Order[9 0 R 10 0 R]>>>>"
        ))
        .object(stream("", b"/A Do /B Do"))
        .object(layer(9, 0))
        .object(layer(10, 50))
        .object("<</Type/OCG/Name(Plan)>>")
        .object("<</Type/OCG/Name(Notes)>>")
        .build()
    };
    let sources = [
        layered("/OFF[10 0 R]"),
        layered("/BaseState/OFF/ON[10 0 R]"),
        layered(""),
    ];
    let pdf = merge(whole(&sources.each_ref().map(Vec::as_slice)));
    let after = rasters(&pdf);
    for (page, source) in sources.iter().enumerate() {
        assert_same_raster(&after[page], &rasters(source)[0]);
    }
    let properties = catalog(&open(&pdf))
        .get::<Dict>(b"OCProperties")
        .expect("layers");
    let layers = references(&properties, b"OCGs");
    let configuration = properties.get::<Dict>(b"D").expect("configuration");
    assert_eq!(layers.len(), 6);
    assert_eq!(references(&configuration, b"Order"), layers);
    assert_eq!(references(&configuration, b"OFF"), [layers[1], layers[2]]);
}

#[test]
fn the_first_document_decides_how_the_file_opens() {
    let source = |entries: &str, title: &str| {
        let source = Source::plain(1)
            .catalog(entries)
            .object(format!("<</Title({title})>>"));
        with_info(&source.build(), 6)
    };
    let first = source(
        "/Lang(de-DE)/URI<</Base(https://example.test/)>>/PageLayout/TwoColumnLeft\
         /Extensions<</ADBE<</ExtensionLevel 3>>>>/OutputIntents[<</S/GTS_PDFA1>>]",
        "First",
    );
    let same = source(
        "/Lang(de-DE)/URI<</Base(https://example.test/)>>/PageLayout/SinglePage\
         /Extensions<</ADBE<</ExtensionLevel 8>>/ISO_<</ExtensionLevel 32001>>>>",
        "Second",
    );
    let other = source("/Lang(en)", "Third");
    let pdf = merge(whole(&[&first, &same]));
    for kept in [
        "/Title(First)",
        "/Lang(de-DE)",
        "/Base(https://example.test/)",
        "/PageLayout/TwoColumnLeft",
        "/ExtensionLevel 3>>",
        "/ExtensionLevel 32001>>",
    ] {
        assert!(contains(&pdf, kept), "{kept}");
    }
    assert!(!contains(&pdf, "Second") && !contains(&pdf, "OutputIntents"));
    // Neither would be true for every page.
    let pdf = merge(whole(&[&first, &other]));
    assert!(!contains(&pdf, "/Lang") && !contains(&pdf, "/Base("));
}

#[test]
fn every_copy_of_a_file_keeps_its_encoded_streams() {
    let source = Source::boxes().build();
    let pdf = merge(whole(&[&source, &source, &source]));
    let streams = |pdf: &[u8]| {
        let pdf = open(pdf);
        let ids = pdf.xref().ids_in_file_order().into_iter();
        ids.filter_map(|id| pdf.xref().get::<Stream>(id))
            .map(|stream| stream.raw_data().to_vec())
            .collect::<Vec<_>>()
    };
    let original = streams(&source);
    assert_eq!(streams(&pdf), vec![original; 3].concat());
}

#[track_caller]
fn assert_refused(merge: PdfMerge, code: ErrorCode, path: &str, message: &str) {
    let error = engine().merge_pdfs(merge).expect_err("refused merge");
    assert_eq!((error.code(), error.path()), (code, Some(path)), "{error}");
    assert!(error.message().contains(message), "{error}");
}

#[test]
fn errors_name_the_file() {
    let source = Source::plain(2).build();
    let unsupported = ErrorCode::UnsupportedPdf;
    let invalid = ErrorCode::InvalidPageSelection;
    assert_refused(PdfMerge::new(), invalid, "sources", "at least one PDF");
    assert_refused(
        whole(&[&source, b"GIF89a"]),
        unsupported,
        "sources[1]",
        "not a PDF",
    );
    assert_refused(
        whole(&[&source, &source, b"%PDF-1.7\n%%EOF"]),
        unsupported,
        "sources[2]",
        "cannot be read",
    );
    let encrypted = String::from_utf8_lossy(&Source::plain(2).uncompressed().build()).replace(
        "/Root 1 0 R",
        "/Root 1 0 R/Encrypt<</Filter/Standard/V 1/R 2/O()/U()/P -44>>",
    );
    assert_refused(
        whole(&[encrypted.as_bytes(), &source]),
        unsupported,
        "sources[0]",
        "encrypted",
    );
    let pages = vec![PageSelection::page(0), PageSelection::page(2)];
    assert_refused(
        whole(&[&source]).pages(source.clone(), pages),
        invalid,
        "sources[1].pages[1]",
        "has 2 pages",
    );
    assert_refused(
        whole(&[&source]).pages(source, vec![]),
        invalid,
        "sources[1].pages",
        "at least one page",
    );
}

#[test]
fn the_limits_apply_to_all_files_together() {
    let source = Source::plain(3).build();
    let merged = |limits: Limits, count: usize| -> Result<Vec<u8>, Error> {
        let options = EngineOptions {
            limits,
            ..engine_options()
        };
        Engine::new(options)?.merge_pdfs(whole(&vec![source.as_slice(); count]))
    };
    let defaults = Limits::default;
    let pages = Limits {
        max_pages: 6,
        ..defaults()
    };
    let bytes = Limits {
        max_asset_bytes: 2 * source.len(),
        ..defaults()
    };
    let work = Limits {
        max_letterhead_parse_bytes: 200_000,
        ..defaults()
    };
    for (limits, count, name) in [
        (pages, 3, "more than 6 pages (maxPages)"),
        (bytes, 3, "maxAssetBytes"),
        // A repeated file takes as much work again.
        (work, 40, "maxLetterheadParseBytes"),
    ] {
        assert!(merged(limits, 2).is_ok(), "{name}");
        let error = merged(limits, count).expect_err(name);
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
        assert!(error.message().contains(name), "{error}");
    }
}

#[test]
fn a_cancelled_merge_stops() {
    let token = CancelToken::new();
    token.cancel();
    let merge = whole(&[&Source::plain(1).build()]).with_cancel(token);
    let error = engine().merge_pdfs(merge).expect_err("cancelled");
    assert_eq!((error.code(), error.path()), (ErrorCode::Aborted, None));
}
