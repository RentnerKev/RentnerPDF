//! The operations behind the ABI, called as a JavaScript host calls them: a
//! request of metadata, buffers the host copies on demand, and the result.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::cell::{Cell, RefCell};

use super::wire::Reader;
use super::{Runtime, abi};

const REGULAR: &[u8] = include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../../../web/src/fonts/NotoSans-Bold.ttf");
const PNG: &[u8] = include_bytes!("../../../../fixtures/images/rgb.png");

thread_local! {
    /// The buffers of the host, for a call in this thread.
    static BUFFERS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
    /// A length the host reports for every buffer instead of its own.
    static REPORTED_LENGTH: Cell<Option<f64>> = const { Cell::new(None) };
    /// What the host does while it copies a buffer.
    static DURING_COPY: Cell<Option<fn()>> = const { Cell::new(None) };
    /// The progress the host received: stage, page, pages and fraction.
    static PROGRESS: RefCell<Vec<(u32, f64, f64, f64)>> = const { RefCell::new(Vec::new()) };
}

/// The host's `progress` import.
pub(super) fn host_progress(stage: u32, page: f64, pages: f64, fraction: f64) {
    PROGRESS.with_borrow_mut(|reports| reports.push((stage, page, pages, fraction)));
}

/// The host's `length` import: -1 for a buffer it cannot read.
pub(super) fn host_length(index: u32) -> f64 {
    REPORTED_LENGTH.get().unwrap_or_else(|| {
        BUFFERS.with_borrow(|buffers| {
            let buffer = buffers.get(index as usize);
            buffer.map_or(-1.0, |buffer| buffer.len() as f64)
        })
    })
}

/// The host's `copy` import: copies a buffer that still has `len` bytes.
pub(super) fn host_copy(index: u32, target: &mut Vec<u8>, len: u32) -> bool {
    if let Some(act) = DURING_COPY.get() {
        act();
    }
    BUFFERS.with_borrow(|buffers| {
        let buffer = buffers.get(index as usize);
        let Some(buffer) = buffer.filter(|buffer| buffer.len() == len as usize) else {
            return false;
        };
        target.extend_from_slice(buffer);
        true
    })
}

/// The metadata of a request, written like the JavaScript facade does.
#[derive(Clone, Default)]
struct Request(Vec<u8>);

impl Request {
    fn flag(mut self, value: bool) -> Self {
        self.0.push(u8::from(value));
        self
    }

    fn u32(mut self, value: u32) -> Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn f64(mut self, value: f64) -> Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn str(mut self, value: &str) -> Self {
        self = self.u32(value.len() as u32);
        self.0.extend_from_slice(value.as_bytes());
        self
    }

    /// The lengths of the host's buffers, which start a render request.
    fn lengths(buffers: &[&[u8]]) -> Self {
        let count = Self::default().u32(buffers.len() as u32);
        let length = |request: Self, buffer: &&[u8]| request.u32(buffer.len() as u32);
        buffers.iter().fold(count, length)
    }
}

/// An error as the facade reads it.
#[derive(Debug)]
struct Failure {
    code: String,
    message: String,
    path: Option<String>,
    details: Vec<(String, String)>,
}

fn call(
    runtime: &mut Runtime,
    op: u32,
    engine: u32,
    request: &Request,
    buffers: &[&[u8]],
) -> Result<(), Failure> {
    BUFFERS.set(buffers.iter().map(|buffer| buffer.to_vec()).collect());
    let target = runtime.request(request.0.len() as u32).expect("a request");
    target.copy_from_slice(&request.0);
    let status = runtime.call(op, engine);
    BUFFERS.take();
    if status == 0 {
        return Ok(());
    }
    assert_eq!(status, 1);
    assert!(runtime.result.part(1).is_empty(), "no PDF with an error");
    let mut report = Reader::new(runtime.result.part(0));
    let failure = Failure {
        code: report.string().unwrap(),
        message: report.string().unwrap(),
        path: report.option(Reader::string).unwrap(),
        details: {
            assert!(report.str().unwrap().contains(": "), "a full description");
            let detail = |entry: &mut Reader<'_>| Ok((entry.string()?, entry.string()?));
            report.list(8, detail).unwrap()
        },
    };
    report.finish().expect("nothing after the details");
    Err(failure)
}

/// Options of an engine with nothing but fonts, which are default fonts if marked so.
fn engine_request(strict: bool, fonts: &[bool]) -> Request {
    let options = Request::default().flag(strict).flag(false).flag(false);
    // No limits, root font size, stylesheets, variables and fallback rules.
    let options = options.u32(0).flag(false).u32(0).u32(0).u32(0);
    let count = options.u32(fonts.len() as u32);
    fonts
        .iter()
        .fold(count, |request, font| request.flag(*font))
}

/// A runtime with an engine that has a default font, and its handle.
fn runtime() -> (Runtime, u32) {
    let mut runtime = Runtime::default();
    call(
        &mut runtime,
        2,
        0,
        &engine_request(false, &[true]),
        &[REGULAR],
    )
    .expect("an engine");
    let handle = Reader::new(runtime.result.part(0)).u32().unwrap();
    (runtime, handle)
}

fn document(children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":100}},"children":[{children}]}}]}}"#
    )
}

#[test]
fn requests_are_zeroed_and_consumed_and_replace_previous_results() {
    let mut runtime = Runtime::default();
    let request = runtime.request(1);
    assert!(request.is_some_and(|request| request == [0]));
    assert_eq!(runtime.call(1, 0), 1);
    assert!(runtime.request.is_empty());
    assert!(!runtime.result.part(0).is_empty());
    assert!(runtime.result.part(1).is_empty());

    assert!(runtime.request(0).is_some());
    assert!(runtime.result.part(0).is_empty());
    assert_eq!(runtime.call(1, 0), 0);
    let version = Reader::new(runtime.result.part(0)).string().unwrap();
    assert_eq!(version, crate::engine_version());
    assert!(runtime.result.part(2).is_empty());
    runtime.release();
    assert!(runtime.result.part(0).is_empty());
}

#[test]
fn large_wire_buffers_are_not_kept() {
    let mut runtime = Runtime::default();
    let large = super::WIRE_CACHE_BYTES as u32 + 1;
    runtime.request(large).expect("a large request");
    runtime.release();
    assert_eq!(runtime.request.capacity(), 0);
    runtime.request(large).expect("a large request");
    assert_eq!(runtime.call(1, 0), 1);
    assert_eq!(runtime.request.capacity(), 0);

    let marked = r#"<rpdf-view debug="1"></rpdf-view>"#.repeat(4000);
    let markup = format!("<rpdf-document><rpdf-page>{marked}</rpdf-page></rpdf-document>");
    let request = Request::default().u32(markup.len() as u32);
    call(&mut runtime, 8, 0, &request, &[markup.as_bytes()]).expect("paths");
    assert!(runtime.result.part(0).len() > super::WIRE_CACHE_BYTES);
    runtime.release();
    assert_eq!(runtime.result.metadata.capacity(), 0);
}

#[test]
fn engines_report_their_limits_and_close() {
    let mut runtime = Runtime::default();
    let request = Request::default().flag(true);
    // Both cache sizes, then limits of which the last one cannot be expressed in 32 bits.
    let request = request.flag(true).u32(1024).flag(true).u32(16).u32(3);
    let request = request.str("maxInputBytes").f64(5000.0);
    let request = request.str("maxFontBytes").f64(1e6);
    let request = request.str("maxAssetBytes").f64(f64::INFINITY);
    let request = request.flag(true).f64(12.0);
    let request = request
        .u32(1)
        .str(".a { color: red }")
        .u32(1)
        .str("main")
        .flag(true)
        .str("a.css");
    let request = request.u32(1).str("--color-brand").str("#123456");
    let request = request
        .u32(1)
        .str("Arab")
        .u32(1)
        .str("Noto Sans")
        .flag(true)
        .str("ar");
    let request = request.u32(2).flag(true).flag(false);
    call(&mut runtime, 2, 0, &request, &[REGULAR, BOLD]).expect("an engine");
    let mut report = Reader::new(runtime.result.part(0));
    let limits: Vec<u32> = (0..4).map(|_| report.u32().unwrap()).collect();
    assert_eq!(limits, [1, 5000, u32::MAX, 1_000_000]);
    report.finish().expect("four values");
    assert_eq!(runtime.engine(1).unwrap().faces().len(), 2);

    // The next engine gets another handle, and closing one leaves the other.
    call(&mut runtime, 2, 0, &engine_request(false, &[]), &[]).expect("an engine");
    runtime.drop_engine(1);
    runtime.drop_engine(1);
    let none = Request::default();
    for op in [3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15] {
        let error = call(&mut runtime, op, 1, &none, &[]).expect_err("a closed engine");
        assert_eq!(error.code, "ENGINE_CLOSED", "{op}");
    }
    call(&mut runtime, 9, 2, &none, &[]).expect("statistics of the open engine");

    runtime.last_handle = u32::MAX;
    let error = call(&mut runtime, 2, 0, &engine_request(false, &[]), &[]).expect_err("no handle");
    assert_eq!(error.code, "INTERNAL");
    let error = call(&mut runtime, 17, 2, &none, &[]).expect_err("an unknown operation");
    assert_eq!(error.message, "unknown WebAssembly operation");
}

#[test]
fn fonts_are_registered_within_the_limit() {
    let (mut runtime, engine) = runtime();
    for is_default in [false, true] {
        let request = Request::default().flag(is_default);
        call(&mut runtime, 3, engine, &request, &[BOLD]).expect("a font");
    }
    let request = Request::default().flag(false);
    let error = call(&mut runtime, 3, engine, &request, &[b"no font"]).expect_err("no font");
    assert_eq!(error.code, "UNSUPPORTED_FONT");
    let error = call(&mut runtime, 3, engine, &request, &[]).expect_err("no buffer");
    assert_eq!(error.message, "cannot read a WebAssembly input buffer");

    // The length is checked before the host copies the font.
    let too_large = [f64::from(u32::MAX), 2f64.powi(32), 1.5, -2.0, f64::NAN];
    for (length, code) in too_large
        .into_iter()
        .zip(["LIMIT_EXCEEDED"].into_iter().chain([""; 4]))
    {
        REPORTED_LENGTH.set(Some(length));
        let error = call(&mut runtime, 3, engine, &request, &[BOLD]).expect_err("a length");
        REPORTED_LENGTH.set(None);
        if code.is_empty() {
            assert!(
                error
                    .message
                    .contains("outside the WebAssembly address range")
            );
        } else {
            assert_eq!(error.code, code);
        }
    }
    // The host changed the buffer after it reported its length.
    REPORTED_LENGTH.set(Some(BOLD.len() as f64 - 1.0));
    let error = call(&mut runtime, 3, engine, &request, &[BOLD]).expect_err("another length");
    REPORTED_LENGTH.set(None);
    assert_eq!(error.code, "INTERNAL");
}

#[test]
fn json_and_markup_render_the_same_pdf() {
    let (mut runtime, engine) = runtime();
    let json = document(r#"{"t":"text","text":"a"}"#);
    let markup = r#"<rpdf-document><rpdf-page size="{&quot;width&quot;:200,&quot;height&quot;:100}"><rpdf-text>a</rpdf-text></rpdf-page></rpdf-document>"#;
    let mut results = Vec::new();
    for (op, source) in [(4, json.as_str()), (5, &json), (6, markup), (7, markup)] {
        let buffers = [source.as_bytes()];
        let mut request = Request::lengths(&buffers);
        if op > 5 {
            request = request.flag(false);
        }
        call(&mut runtime, op, engine, &request, &buffers).expect("a PDF");
        results.push(runtime.result.part(1).to_vec());
        // Only the detailed operations report the page count and more.
        assert_eq!(runtime.result.part(0).is_empty(), op % 2 == 0, "{op}");
    }
    assert!(results[0].starts_with(b"%PDF-"));
    assert!(results.iter().all(|pdf| *pdf == results[0]));
}

#[test]
fn detailed_renders_report_warnings_breaks_and_images() {
    let (mut runtime, engine) = runtime();
    let json = document(
        r#"{"t":"text","text":"a","className":"pading-4"},{"t":"view","className":"h-[90pt]"},{"t":"image","asset":0,"className":"w-[20pt]"}"#,
    );
    let buffers = [json.as_bytes(), PNG];
    let request = Request::lengths(&buffers);
    call(&mut runtime, 5, engine, &request, &buffers).expect("a PDF");
    let mut report = Reader::new(runtime.result.part(0));
    let pages = report.u32().unwrap();
    assert!(pages > 1, "{pages}");

    assert_eq!(report.u32().unwrap(), 1, "one warning");
    assert_eq!(report.str().unwrap(), "UNKNOWN_CLASS");
    assert!(report.str().unwrap().contains("unknown class"));
    let optional = |report: &mut Reader<'_>| report.option(Reader::string).unwrap();
    assert_eq!(
        optional(&mut report).as_deref(),
        Some("pages[0].children[0]")
    );
    assert_eq!(optional(&mut report).as_deref(), Some("pading-4"));
    assert_eq!(optional(&mut report).as_deref(), Some("p-4"));

    let breaks = report.u32().unwrap();
    assert!(breaks > 0);
    for _ in 0..breaks {
        assert!(report.u32().unwrap() < pages);
        assert!(report.str().unwrap().starts_with("pages[0]"));
        assert!(!report.str().unwrap().is_empty());
        assert!(!report.str().unwrap().is_empty());
    }

    assert_eq!(report.u32().unwrap(), 1, "one image");
    assert!(report.u32().unwrap() < pages);
    assert_eq!(report.str().unwrap(), "pages[0].children[2]");
    let (width, height) = (report.u32().unwrap(), report.u32().unwrap());
    let (dpi_x, dpi_y) = (report.f64().unwrap(), report.f64().unwrap());
    assert!(
        (dpi_x - f64::from(width) / 20.0 * 72.0).abs() < 0.1,
        "{dpi_x}"
    );
    assert!(height > 0 && dpi_y > 0.0);
    assert!(report.u32().unwrap() > 0, "embedded bytes");
    assert!(!report.str().unwrap().is_empty());
    report.finish().expect("nothing after the image");
}

#[test]
fn markup_takes_the_cells_of_tables_from_a_channel() {
    let (mut runtime, engine) = runtime();
    let columns = "[{&quot;header&quot;:&quot;Item&quot;,&quot;text&quot;:{&quot;at&quot;:0,&quot;len&quot;:2}},{&quot;values&quot;:{&quot;at&quot;:0,&quot;len&quot;:2}}]";
    let markup = format!(
        r#"<rpdf-document><rpdf-page><rpdf-table rows="2" columns="{columns}"></rpdf-table></rpdf-page></rpdf-document>"#
    );
    let ends: Vec<u8> = [1_u32, 3].into_iter().flat_map(u32::to_le_bytes).collect();
    let values: Vec<u8> = [1.0_f64, 2.0]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    let buffers: [&[u8]; 4] = [markup.as_bytes(), b"abc", &ends, &values];
    let channel = |fields: u32, indices: [f64; 3]| {
        let request = Request::lengths(&buffers).flag(true).u32(fields);
        indices.into_iter().fold(request, Request::f64)
    };
    let mut render = |request: &Request| call(&mut runtime, 6, engine, request, &buffers);
    render(&channel(3, [0.0, 1.0, 2.0])).expect("a table");
    let message = |result: Result<(), Failure>| result.expect_err("a wrong channel").message;
    assert_eq!(
        message(render(&channel(2, [0.0, 1.0, 2.0]))),
        "the channel must have three index fields"
    );
    for (indices, field) in [
        ([0.5, 1.0, 2.0], "text"),
        ([0.0, -2.0, 2.0], "ends"),
        ([0.0, 1.0, f64::NAN], "values"),
    ] {
        let expected = format!("channel.{field} must be an asset index");
        assert_eq!(message(render(&channel(3, indices))), expected);
    }
    assert!(message(render(&channel(3, [0.0, 1.0, 9.0]))).contains("asset 9 does not exist"));
    // A channel without the buffers that the columns need.
    render(&channel(3, [-1.0, -1.0, -1.0])).expect_err("no cells");
}

#[test]
fn renders_fail_with_the_path_of_the_problem() {
    let (mut runtime, engine) = runtime();
    let json = document(r#"{"t":"image","asset":0}"#);
    let buffers: [&[u8]; 2] = [json.as_bytes(), b"no image"];
    let request = Request::lengths(&buffers);
    let error = call(&mut runtime, 4, engine, &request, &buffers).expect_err("no image");
    assert_eq!(error.path.as_deref(), Some("pages[0].children[0]"));

    let error = call(&mut runtime, 4, engine, &Request::lengths(&[]), &[]).expect_err("no input");
    assert_eq!(error.message, "the render needs an input buffer");
    // The host must still have every announced buffer.
    let error = call(&mut runtime, 4, engine, &request, &buffers[..1]).expect_err("no asset");
    assert_eq!(error.code, "INTERNAL");
    let request = Request::default().u32(1).u32(u32::MAX);
    let error = call(&mut runtime, 4, engine, &request, &buffers).expect_err("a huge input");
    assert_eq!(error.code, "LIMIT_EXCEEDED");
    assert!(error.details.is_empty());
}

#[test]
fn malformed_metadata_is_rejected() {
    let mut runtime = Runtime::default();
    let complete = engine_request(false, &[]);
    for length in 0..complete.0.len() {
        let request = Request(complete.0[..length].to_vec());
        let error = call(&mut runtime, 2, 0, &request, &[]).expect_err("a truncated request");
        assert_eq!(
            error.message, "truncated WebAssembly request metadata",
            "{length}"
        );
    }
    let error = |request: Request, runtime: &mut Runtime| {
        let error = call(runtime, 2, 0, &request, &[]).expect_err("a malformed request");
        error.message
    };
    assert_eq!(
        error(complete.flag(false), &mut runtime),
        "trailing WebAssembly request metadata"
    );
    assert_eq!(
        error(Request(vec![2]), &mut runtime),
        "invalid boolean in WebAssembly request metadata"
    );
    let start = Request::default()
        .flag(false)
        .flag(false)
        .flag(false)
        .u32(1);
    let mut no_text = start.clone().u32(4);
    no_text.0.extend([0xFF; 12]);
    assert_eq!(
        error(no_text, &mut runtime),
        "invalid UTF-8 in WebAssembly request metadata"
    );
    assert_eq!(
        error(start.str("maxWidgets").f64(1.0), &mut runtime),
        "unknown limit maxWidgets"
    );
    // A count that the request cannot hold does not allocate.
    let huge = Request::default().u32(u32::MAX);
    let (mut runtime, engine) = self::runtime();
    let error = call(&mut runtime, 4, engine, &huge, &[]).expect_err("a huge count");
    assert_eq!(error.message, "truncated WebAssembly request metadata");
}

#[test]
fn debug_paths_point_at_the_marked_elements() {
    let mut runtime = Runtime::default();
    let markup = r#"<rpdf-document><rpdf-page debug="1"><rpdf-view debug="2"></rpdf-view></rpdf-page></rpdf-document>"#;
    let request = Request::default().u32(markup.len() as u32);
    call(&mut runtime, 8, 0, &request, &[markup.as_bytes()]).expect("paths");
    let mut report = Reader::new(runtime.result.part(0));
    let entry = |entry: &mut Reader<'_>| Ok((entry.string()?, entry.string()?));
    let paths = report.list(8, entry).unwrap();
    let expected = [("pages[0]", "1"), ("pages[0].children[0]", "2")];
    assert_eq!(
        paths,
        expected.map(|(path, id)| (path.to_owned(), id.to_owned()))
    );
}

#[test]
fn statistics_and_theme_warnings_belong_to_the_engine() {
    let (mut runtime, engine) = runtime();
    let none = Request::default();
    call(&mut runtime, 10, engine, &none, &[]).expect("warnings");
    assert_eq!(runtime.result.part(0), [0; 4]);

    // Runs are kept as soon as they were seen twice.
    let json = document(r#"{"t":"text","text":"cached"}"#);
    let buffers = [json.as_bytes()];
    for _ in 0..3 {
        let request = Request::lengths(&buffers);
        call(&mut runtime, 4, engine, &request, &buffers).expect("a PDF");
    }
    call(&mut runtime, 9, engine, &none, &[]).expect("statistics");
    let mut report = Reader::new(runtime.result.part(0));
    let [runs, hits, misses, images, active, queued] =
        std::array::from_fn(|_| report.f64().unwrap());
    assert!(runs > 0.0 && hits > 0.0 && misses > 0.0);
    assert_eq!([images, active, queued], [0.0; 3]);

    // A root font size that does not exist.
    let request = Request::default()
        .flag(false)
        .flag(false)
        .flag(false)
        .u32(0);
    let request = request.flag(true).f64(-3.0).u32(0).u32(0).u32(0).u32(0);
    call(&mut runtime, 2, 0, &request, &[]).expect("an engine");
    call(&mut runtime, 10, engine + 1, &none, &[]).expect("warnings");
    let mut report = Reader::new(runtime.result.part(0));
    assert_eq!(report.u32().unwrap(), 1);
    assert_eq!(report.str().unwrap(), "INVALID_THEME");
}

#[cfg(feature = "live-preview")]
#[test]
fn previews_return_a_draw_list_or_the_pdf() {
    let (mut runtime, engine) = runtime();
    let json = document(r#"{"t":"text","className":"pading-4","text":"a"}"#);
    let markup = r#"<rpdf-document><rpdf-page><rpdf-text class="pading-4">a</rpdf-text></rpdf-page></rpdf-document>"#;
    for (op, source) in [(11, json.as_str()), (12, markup)] {
        let buffers = [source.as_bytes()];
        let mut fields = Request::lengths(&buffers);
        if op == 12 {
            fields = fields.flag(false);
        }
        // The second request asks for version 3 and the PDF.
        for (request, start) in [("", b"RPDL"), ("AwAB", b"%PDF")] {
            let request = fields.clone().str(request);
            call(&mut runtime, op, engine, &request, &buffers).expect("a preview");
            assert!(runtime.result.part(1).starts_with(start), "{op}");
            // The page count and the warnings of a detailed render.
            let mut report = Reader::new(runtime.result.part(0));
            assert_eq!(report.u32().unwrap(), 1);
            assert_eq!(report.u32().unwrap(), 1);
            assert_eq!(report.str().unwrap(), "UNKNOWN_CLASS");
        }
        call(&mut runtime, op, engine, &fields.str("AwAA"), &buffers).expect_err("a request");
    }
}

#[test]
fn renders_report_their_progress_to_the_host() {
    let (mut runtime, engine) = runtime();
    let pages = (0..3)
        .map(|_| r#"{"size":{"width":200,"height":100},"children":[{"t":"text","text":"a"}]}"#)
        .collect::<Vec<_>>()
        .join(",");
    let json = format!(r#"{{"v":1,"pages":[{pages}]}}"#);
    let buffers = [json.as_bytes()];
    PROGRESS.take();
    call(
        &mut runtime,
        4,
        engine,
        &Request::lengths(&buffers),
        &buffers,
    )
    .expect("a PDF");
    let reports = PROGRESS.take();
    assert_eq!(reports.first(), Some(&(0, -1.0, -1.0, 0.0)));
    assert_eq!(reports.last(), Some(&(4, 3.0, 3.0, 1.0)));
    // Every written page with the page count.
    let written = reports
        .iter()
        .filter(|report| report.0 == 2)
        .map(|report| (report.1, report.2))
        .collect::<Vec<_>>();
    assert_eq!(written, [(0.0, 3.0), (1.0, 3.0), (2.0, 3.0), (3.0, 3.0)]);
    // A failed render stops before its end.
    let invalid = r#"{"v":1,"pages":[{"children":[{"t":"nope"}]}]}"#;
    let buffers = [invalid.as_bytes()];
    call(
        &mut runtime,
        4,
        engine,
        &Request::lengths(&buffers),
        &buffers,
    )
    .expect_err("invalid");
    assert!(PROGRESS.take().iter().all(|report| report.0 < 4));
}

#[test]
fn exports_share_one_runtime_per_thread() {
    assert_eq!(abi::rpdf_abi_version(), 1);
    assert_eq!(abi::rpdf_ir_version(), crate::ir::IR_VERSION);
    let max_font_bytes = crate::Limits::default().max_font_bytes;
    assert_eq!(abi::rpdf_default_max_font_bytes() as usize, max_font_bytes);

    assert_ne!(abi::rpdf_request(0), 0);
    assert_eq!(abi::rpdf_call(1, 0), 0);
    let version = crate::engine_version();
    assert_eq!(abi::rpdf_result_len(0) as usize, 4 + version.len());
    assert_ne!(abi::rpdf_result_ptr(0), 0);
    assert_eq!((abi::rpdf_result_len(1), abi::rpdf_result_ptr(1)), (0, 0));
    abi::rpdf_release();
    assert_eq!(abi::rpdf_result_len(0), 0);

    // Zeros are the default options of an engine without fonts.
    let options = engine_request(false, &[]).0;
    assert!(options.iter().all(|byte| *byte == 0));
    assert_ne!(abi::rpdf_request(options.len() as u32), 0);
    assert_eq!(abi::rpdf_call(2, 0), 0);
    abi::rpdf_request(0);
    assert_eq!(abi::rpdf_call(9, 1), 0);
    abi::rpdf_engine_drop(1);
    abi::rpdf_request(0);
    assert_eq!(abi::rpdf_call(9, 1), 1);
}

#[test]
fn calls_from_the_host_during_a_call_fail() {
    BUFFERS.set(vec![Vec::new()]);
    DURING_COPY.set(Some(|| {
        assert_eq!(abi::rpdf_request(1), 0);
        assert_eq!(abi::rpdf_call(1, 0), 2);
        assert_eq!((abi::rpdf_result_len(0), abi::rpdf_result_ptr(0)), (0, 0));
        // These change nothing, the call still finishes.
        abi::rpdf_release();
        abi::rpdf_engine_drop(1);
        DURING_COPY.set(None);
    }));
    // The debug paths of an empty document.
    abi::rpdf_request(4);
    assert_eq!(abi::rpdf_call(8, 0), 0);
    assert!(DURING_COPY.get().is_none(), "the host was called");
    assert_eq!(abi::rpdf_result_len(0), 4);
}

#[test]
fn selected_pages_become_a_new_document() {
    let (mut runtime, engine) = runtime();
    let source = crate::Engine::new(crate::EngineOptions::default())
        .unwrap()
        .render(br#"{"v":1,"pages":[{},{},{}]}"#)
        .expect("three pages");
    // The last two pages turned, then the first one.
    let request = Request::default().u32(2);
    let request = request.u32(1).u32(2).u32(90).u32(0).u32(0).u32(0);
    call(&mut runtime, 13, engine, &request, &[&source]).expect("an export");
    let exported = crate::pdf::syntax::Pdf::new(runtime.result.part(1).to_vec());
    assert_eq!(exported.expect("a PDF").pages().len(), 3);

    let request = Request::default().u32(1).u32(3).u32(3).u32(0);
    let error = call(&mut runtime, 13, engine, &request, &[&source]).expect_err("no fourth page");
    assert_eq!(error.code, "INVALID_PAGE_SELECTION");
    let request = Request::default().u32(1).u32(0).u32(0).u32(0);
    let error = call(&mut runtime, 13, engine, &request, &[b"text"]).expect_err("no PDF");
    assert_eq!(error.code, "UNSUPPORTED_PDF");
}

#[test]
fn a_pdf_is_encrypted_with_the_seed_of_the_host() {
    let (mut runtime, engine) = runtime();
    let source = crate::Engine::new(crate::EngineOptions::default())
        .unwrap()
        .render(br#"{"v":1,"pages":[{}]}"#)
        .expect("a PDF");
    let request = Request::default().str("user").str("owner").u32(0);
    let mut encrypt = |seed: &[u8]| {
        call(&mut runtime, 16, engine, &request, &[&source, seed])
            .map(|()| runtime.result.part(1).to_vec())
    };
    let first = encrypt(&[1; 32]).expect("an encrypted PDF");
    assert!(first.windows(8).any(|bytes| bytes == b"/Encrypt"));
    assert!(first == encrypt(&[1; 32]).expect("the same file"));
    assert!(first != encrypt(&[2; 32]).expect("other keys"));
    let error = encrypt(&[1; 31]).expect_err("a short seed");
    assert!(error.message.contains("32 bytes"), "{}", error.message);
}

#[test]
fn the_invoice_of_a_pdf_has_its_name_in_the_metadata() {
    let (mut runtime, engine) = runtime();
    let attachments = r#"{"v":1,"attachments":[{"asset":0,"name":"factur-x.xml","mimeType":"text/xml"}],"pages":[{}]}"#;
    let xml = b"<rsm:CrossIndustryInvoice/>";
    let input = crate::RenderInput::new(attachments.as_bytes()).with_assets(vec![xml.to_vec()]);
    let source = crate::Engine::new(crate::EngineOptions::default())
        .unwrap()
        .render(input)
        .expect("a PDF with an attachment");
    call(&mut runtime, 15, engine, &Request::default(), &[&source]).expect("a search");
    let mut metadata = Reader::new(runtime.result.part(0));
    assert_eq!(
        metadata.option(Reader::string).unwrap().as_deref(),
        Some("factur-x.xml")
    );
    metadata.finish().expect("nothing after the name");
    assert_eq!(runtime.result.part(1), xml);

    let plain = crate::Engine::new(crate::EngineOptions::default())
        .unwrap()
        .render(br#"{"v":1,"pages":[{}]}"#)
        .expect("a PDF");
    call(&mut runtime, 15, engine, &Request::default(), &[&plain]).expect("a search");
    assert_eq!(runtime.result.part(0), [0]);
    assert!(runtime.result.part(1).is_empty());

    let error =
        call(&mut runtime, 15, engine, &Request::default(), &[b"text"]).expect_err("no PDF");
    assert_eq!(error.code, "UNSUPPORTED_PDF");
    let request = Request::default().u32(0);
    let error = call(&mut runtime, 15, engine, &request, &[&source]).expect_err("extra metadata");
    assert_eq!(error.code, "INVALID_DOCUMENT");
}

#[test]
fn a_dictionary_of_the_host_is_checked() {
    let lao = include_bytes!("../../text/segmentation/dictionaries/lo.trie");
    let mut file = (lao.len() as u32).to_le_bytes().to_vec();
    let params = ::brotli::enc::BrotliEncoderParams {
        quality: 5,
        ..Default::default()
    };
    ::brotli::BrotliCompress(&mut &lao[..], &mut file, &params).unwrap();

    let mut runtime = Runtime::default();
    let mut supply = |slot, file: &[u8]| {
        let request = Request::default().u32(slot);
        call(&mut runtime, 17, 0, &request, &[file])
    };
    supply(1, &file).expect("a dictionary");
    for (slot, file) in [(1, &b"<!doctype html>"[..]), (4, &file)] {
        let failure = supply(slot, file).expect_err("no dictionary");
        assert_eq!(failure.code, "INTERNAL");
        assert_eq!(failure.message, "the file holds no dictionary");
    }
}
