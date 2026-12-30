//! How a file asks a reader to open it.

use rentnerpdf::ir::{InitialLayout, InitialSidebar, InitialView, InitialZoom, ZoomFit};
use rentnerpdf::viewer::{Document, LayoutDocument};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use super::make_pdf_with_catalog;

fn view(catalog: &str) -> InitialView {
    objects(catalog, &[])
}

/// Pages are the objects 4 and 5, `objects` start at 6.
fn objects(catalog: &str, objects: &[&str]) -> InitialView {
    let pdf = make_pdf_with_catalog(2, "/MediaBox [0 0 200 100]", "", objects, catalog);
    Document::open(pdf).unwrap().initial_view().clone()
}

const FULL: &str = r#"{"v":1,"initialView":{"page":2,"zoom":"page-width","layout":"spread-after-cover","scroll":false,"sidebar":"outline","print":true},"pages":[{"children":[{"t":"text","text":"One"}]},{"children":[{"t":"text","text":"Two"}]}]}"#;

fn font() -> Vec<u8> {
    include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()
}

#[test]
fn the_viewer_reads_what_the_engine_writes() {
    let expected = InitialView {
        page: Some(2),
        zoom: Some(InitialZoom::Fit(ZoomFit::PageWidth)),
        layout: Some(InitialLayout::SpreadAfterCover),
        scroll: Some(false),
        sidebar: Some(InitialSidebar::Outline),
        print: None,
    };
    let engine = Engine::new(EngineOptions {
        fonts: vec![font()],
        ..EngineOptions::default()
    })
    .unwrap();
    let pdf = engine.render(RenderInput::new(FULL.as_bytes())).unwrap();
    assert_eq!(*Document::open(pdf).unwrap().initial_view(), expected);

    let layout = LayoutDocument::open(FULL.as_bytes().to_vec(), vec![font()], vec![]).unwrap();
    let view = layout.initial_view();
    assert_eq!((view.page, view.zoom), (expected.page, expected.zoom));
    assert_eq!(
        (view.layout, view.sidebar),
        (expected.layout, expected.sidebar)
    );
}

#[test]
fn files_of_others_open_at_their_page() {
    let page_two = |zoom| InitialView {
        page: Some(2),
        zoom,
        ..InitialView::default()
    };
    let fit = Some(InitialZoom::Fit(ZoomFit::Page));
    let width = Some(InitialZoom::Fit(ZoomFit::PageWidth));
    for (action, zoom) in [
        ("[5 0 R /Fit]", fit),
        ("[5 0 R /FitB]", fit),
        ("[5 0 R /FitH 100]", width),
        ("[5 0 R /FitBH 100]", width),
        ("[5 0 R /FitV 0]", None),
        ("[5 0 R /XYZ null null null]", None),
        ("[5 0 R /XYZ 0 100 0]", None),
        ("[5 0 R /XYZ 0 100 0.00001]", None),
        (
            "[5 0 R /XYZ 0 100 9999999999999999999999999999999999999999]",
            None,
        ),
        ("[5 0 R /XYZ 0 100 1.25]", Some(InitialZoom::Factor(1.25))),
        ("<< /S /GoTo /D [5 0 R /Fit] >>", fit),
        (
            "<< /S /Named /N /Print /Next << /S /GoTo /D [5 0 R /Fit] >> >>",
            fit,
        ),
    ] {
        assert_eq!(
            view(&format!("/OpenAction {action}")),
            page_two(zoom),
            "{action}"
        );
    }
    assert_eq!(
        objects(
            "/OpenAction 6 0 R /Dests 7 0 R",
            &[
                "<< /S /GoTo /D /start >>",
                "<< /start << /D [5 0 R /Fit] >> >>"
            ],
        ),
        page_two(fit)
    );
    // The parts of a destination can be objects of their own.
    for (action, object, zoom) in [
        (
            "[5 0 R /XYZ null null 6 0 R]",
            "1.25",
            Some(InitialZoom::Factor(1.25)),
        ),
        (
            "[5 0 R /XYZ 6 0 R null 1.25]",
            "10",
            Some(InitialZoom::Factor(1.25)),
        ),
        ("[5 0 R 6 0 R]", "/Fit", fit),
        ("[5 0 R /XYZ null null 6 0 R]", "/Fit", None),
    ] {
        assert_eq!(
            objects(&format!("/OpenAction {action}"), &[object]),
            page_two(zoom),
            "{action} {object}"
        );
    }
}

#[test]
fn what_cannot_be_read_is_left_out() {
    for catalog in [
        "",
        "/OpenAction << /S /JavaScript /JS (this.print\\(\\);) >>",
        "/OpenAction << /S /Named /N /Print >>",
        "/OpenAction [9 0 R /Fit]",
        "/OpenAction (missing)",
        "/PageLayout /Unknown /PageMode /FullScreen",
        "/PageLayout 3 /PageMode (UseNone)",
    ] {
        assert_eq!(view(catalog), InitialView::default(), "{catalog}");
    }
}

#[test]
fn layouts_and_sidebars_have_their_names() {
    for (name, layout, scroll) in [
        ("SinglePage", InitialLayout::Single, Some(false)),
        ("OneColumn", InitialLayout::Single, None),
        ("TwoPageLeft", InitialLayout::Spread, Some(false)),
        ("TwoColumnLeft", InitialLayout::Spread, None),
        ("TwoPageRight", InitialLayout::SpreadAfterCover, Some(false)),
        ("TwoColumnRight", InitialLayout::SpreadAfterCover, None),
    ] {
        let view = view(&format!("/PageLayout /{name}"));
        assert_eq!((view.layout, view.scroll), (Some(layout), scroll), "{name}");
    }
    for (name, sidebar) in [
        ("UseOutlines", InitialSidebar::Outline),
        ("UseThumbs", InitialSidebar::Thumbnails),
        ("UseAttachments", InitialSidebar::Attachments),
        ("UseNone", InitialSidebar::None),
    ] {
        assert_eq!(
            view(&format!("/PageMode /{name}")).sidebar,
            Some(sidebar),
            "{name}"
        );
    }
}
