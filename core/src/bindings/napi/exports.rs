//! Exports of the native JavaScript module.

use crate::{CancelToken, Error, ErrorCode, Limits, PageSelection, PdfEncryption, Permissions};

use super::completion::OutputKind;
use super::js::{self, Callback, Env, Field, Result, Value};
use super::{Format, Input, NativeEngine, guarded, options, warnings};

/// Declares a function that JavaScript calls with up to `$count` arguments.
macro_rules! callback {
    ($name:ident, $count:literal, |$env:ident, $args:ident| $body:block) => {
        struct $name;

        impl js::Function<$count> for $name {
            fn call<'js>($env: &mut Env<'js>, $args: js::Args<'js, $count>) -> Result<Value<'js>> $body
        }
    };
}

fn byte_array<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Vec<Value<'js>>> {
    env.read_array(value, |value| {
        env.require_byte_kind(value)?;
        Ok(value)
    })
}

fn optional_bytes<'js>(env: &Env<'js>, value: Option<Value<'js>>) -> Result<Vec<Value<'js>>> {
    env.optional(value)?
        .map_or_else(|| Ok(Vec::new()), |value| byte_array(env, value))
}

fn input<'js, const N: usize>(
    env: &Env<'js>,
    args: &js::Args<'js, N>,
    markup: bool,
) -> Result<Input<'js>> {
    let data = args.required(0)?;
    if args.arg(1).is_some() || (markup && args.arg(2).is_some()) {
        env.require_byte_kind(data)?;
    }
    let assets = optional_bytes(env, args.arg(1))?;
    let format = if markup {
        Format::Markup(options::channel(env, args.arg(2))?)
    } else {
        Format::Json
    };
    Ok(Input {
        data: env.inspect_bytes(data)?,
        assets: assets
            .into_iter()
            .map(|asset| env.inspect_bytes(asset))
            .collect::<Result<_>>()?,
        format,
    })
}

fn cancel<'js>(env: &Env<'js>, value: Option<Value<'js>>) -> Result<Option<CancelToken>> {
    env.optional(value)?
        .map(|value| {
            env.unwrap::<CancelToken>(value)
                .map(|token| (*token).clone())
        })
        .transpose()
}

callback!(NewEngine, 3, |env, args| {
    args.require_new(env)?;
    let fonts = byte_array(env, args.required(0)?)?;
    let default_fonts = optional_bytes(env, args.arg(1))?;
    let options = options::engine(env, args.arg(2))?;
    let inspect = |fonts: Vec<_>| {
        fonts
            .into_iter()
            .map(|font| env.inspect_bytes(font))
            .collect::<Result<_>>()
    };
    let fonts = inspect(fonts)?;
    let default_fonts = inspect(default_fonts)?;
    let engine = NativeEngine::create(env, fonts, default_fonts, options)?;
    env.wrap(args.this, engine)?;
    Ok(args.this)
});

callback!(RegisterFont, 1, |env, args| {
    let font = args.required(0)?;
    env.unwrap::<NativeEngine>(args.this)?
        .register_font(env, font)?;
    env.undefined()
});

callback!(Close, 0, |env, args| {
    env.unwrap::<NativeEngine>(args.this)?.close();
    env.undefined()
});

callback!(IsClosed, 0, |env, args| {
    env.boolean(env.unwrap::<NativeEngine>(args.this)?.closed())
});

callback!(ThemeWarnings, 0, |env, args| {
    let open = env.unwrap::<NativeEngine>(args.this)?.open()?;
    warnings(env, open.engine.theme_warnings())
});

callback!(Threads, 0, |env, args| {
    let open = env.unwrap::<NativeEngine>(args.this)?.open()?;
    env.number(f64::from(
        u32::try_from(open.engine.threads()).unwrap_or(u32::MAX),
    ))
});

callback!(Stats, 0, |env, args| {
    let open = env.unwrap::<NativeEngine>(args.this)?.open()?;
    let stats = open.engine.stats();
    env.object_with(&[
        Field::named(c"shapedRuns", env.number(stats.shaped_runs as f64)?),
        Field::named(c"shapedRunHits", env.number(stats.shaped_run_hits as f64)?),
        Field::named(
            c"shapedRunMisses",
            env.number(stats.shaped_run_misses as f64)?,
        ),
        Field::named(
            c"imageCacheBytes",
            env.number(stats.image_cache_bytes as f64)?,
        ),
        Field::named(c"rendersActive", env.number(stats.renders_active as f64)?),
        Field::named(c"rendersQueued", env.number(stats.renders_queued as f64)?),
    ])
});

callback!(RenderSync, 2, |env, args| {
    let input = input(env, &args, false)?;
    env.unwrap::<NativeEngine>(args.this)?
        .render_sync(env, input, false)
});

callback!(RenderDetailedSync, 2, |env, args| {
    let input = input(env, &args, false)?;
    env.unwrap::<NativeEngine>(args.this)?
        .render_sync(env, input, true)
});

callback!(RenderMarkupSync, 3, |env, args| {
    let input = input(env, &args, true)?;
    env.unwrap::<NativeEngine>(args.this)?
        .render_sync(env, input, false)
});

/// An optional progress callback.
fn progress<'js>(env: &Env<'js>, value: Option<Value<'js>>) -> Result<Option<Value<'js>>> {
    env.optional(value)?
        .map(|value| env.require_function(value, "the progress callback must be a function"))
        .transpose()
}

/// The asynchronous renders: the input, then the cancel token and the
/// progress callback in the last two arguments.
fn render_async_call<'js, const N: usize>(
    env: &mut Env<'js>,
    args: &js::Args<'js, N>,
    markup: bool,
    kind: OutputKind,
) -> Result<Value<'js>> {
    let input = input(env, args, markup)?;
    let cancel = cancel(env, args.arg(N - 2))?;
    let progress = progress(env, args.arg(N - 1))?;
    env.unwrap::<NativeEngine>(args.this)?
        .render_async(env, input, cancel, progress, kind)
}

callback!(Render, 4, |env, args| {
    render_async_call(env, &args, false, OutputKind::Pdf)
});

callback!(RenderDetailed, 4, |env, args| {
    render_async_call(env, &args, false, OutputKind::Detailed)
});

callback!(RenderMarkup, 5, |env, args| {
    render_async_call(env, &args, true, OutputKind::Pdf)
});

callback!(RenderMarkupDetailed, 5, |env, args| {
    render_async_call(env, &args, true, OutputKind::Detailed)
});

// The draw list or PDF of a live preview. The request comes before the token.
#[cfg(feature = "live-preview")]
callback!(RenderPreview, 5, |env, args| {
    let request = env.read_string(args.required(2)?)?;
    render_async_call(env, &args, false, OutputKind::Preview(request))
});

#[cfg(feature = "live-preview")]
callback!(RenderMarkupPreview, 6, |env, args| {
    let request = env.read_string(args.required(3)?)?;
    render_async_call(env, &args, true, OutputKind::Preview(request))
});

fn invalid_selection() -> Error {
    Error::new(
        ErrorCode::InvalidPageSelection,
        "a page selection consists of three whole numbers",
    )
}

fn page_numbers<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Vec<u32>> {
    env.read_array(value, |value| {
        options::integer(env.read_double(value)?, u32::MAX)
            .ok_or_else(|| invalid_selection().into())
    })
}

/// The first page, the last page and the rotation of every entry.
fn page_selections<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Vec<PageSelection>> {
    let numbers = page_numbers(env, value)?;
    let (entries, rest) = numbers.as_chunks();
    if !rest.is_empty() {
        return Err(invalid_selection().into());
    }
    Ok(entries
        .iter()
        .map(|&[first, last, rotation]| PageSelection::from_parts(first, last, rotation))
        .collect())
}

callback!(ExportPages, 3, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let pages = page_selections(env, args.required(1)?)?;
    let cancel = cancel(env, args.arg(2))?;
    let source = env.inspect_bytes(source)?;
    env.unwrap::<NativeEngine>(args.this)?
        .export_pages(env, source, pages, cancel)
});

callback!(MergePdfs, 3, |env, args| {
    let sources = byte_array(env, args.required(0)?)?;
    let parts = page_numbers(env, args.required(1)?)?;
    let cancel = cancel(env, args.arg(2))?;
    let sources = sources
        .into_iter()
        .map(|source| env.inspect_bytes(source))
        .collect::<Result<_>>()?;
    env.unwrap::<NativeEngine>(args.this)?
        .merge_pdfs(env, sources, &parts, cancel)
});

/// The protection of a PDF from the arguments after its bytes: the user
/// password, the owner password, the permissions and the seed.
fn protection<'js>(
    env: &mut Env<'js>,
    args: &js::Args<'js, 6>,
) -> Result<impl FnOnce(Vec<u8>) -> PdfEncryption + use<>> {
    let user = env.read_string(args.required(1)?)?;
    let owner = env.read_string(args.required(2)?)?;
    let permissions = options::integer(env.read_double(args.required(3)?)?, u32::MAX)
        .map(Permissions::from_bits)
        .ok_or(js::Error::Argument(
            "the permissions must be a whole number",
        ))?;
    let seed = args.required(4)?;
    env.require_byte_kind(seed)?;
    let seed = env.inspect_bytes(seed)?;
    let seed = env.snapshot_shared(seed)?;
    let seed = <[u8; 32]>::try_from(env.bytes().view(seed)?)
        .map_err(|_| js::Error::Argument("the seed must have 32 bytes"))?;
    Ok(move |source| PdfEncryption::new(source, user, owner, seed).with_permissions(permissions))
}

callback!(EncryptPdf, 6, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let protect = protection(env, &args)?;
    let cancel = cancel(env, args.arg(5))?;
    let source = env.inspect_bytes(source)?;
    env.unwrap::<NativeEngine>(args.this)?
        .encrypt_pdf(env, source, protect, cancel)
});

callback!(EncryptPdfSync, 6, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let protect = protection(env, &args)?;
    let source = env.inspect_bytes(source)?;
    env.unwrap::<NativeEngine>(args.this)?
        .encrypt_pdf_sync(env, source, protect)
});

callback!(GetInvoiceFile, 2, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let cancel = cancel(env, args.arg(1))?;
    let source = env.inspect_bytes(source)?;
    env.unwrap::<NativeEngine>(args.this)?
        .invoice_file(env, source, cancel)
});

callback!(NewCancel, 0, |env, args| {
    args.require_new(env)?;
    env.wrap(args.this, CancelToken::default())?;
    Ok(args.this)
});

callback!(CancelRender, 0, |env, args| {
    env.unwrap::<CancelToken>(args.this)?.cancel();
    env.undefined()
});

callback!(Cancelled, 0, |env, args| {
    env.boolean(env.unwrap::<CancelToken>(args.this)?.is_cancelled())
});

callback!(EngineVersion, 0, |env, _args| {
    env.string(crate::engine_version())
});

callback!(IrVersion, 0, |env, _args| {
    env.number(f64::from(crate::ir::IR_VERSION))
});

callback!(MarkupDebugPaths, 1, |env, args| {
    let markup = env.inspect_bytes(args.required(0)?)?;
    let markup = env.snapshot_shared(markup)?;
    let view = env.bytes().view(markup)?;
    // The markup was rendered by an engine whose limits may exceed the
    // defaults; the markup builder still bounds the element depth.
    let limits = Limits::unlimited();
    let entries = guarded(|| Ok(crate::markup::debug_paths(view, &limits)))?;
    env.array(entries.iter(), |entry| {
        env.object_with(&[
            Field::named(c"path", env.string(&entry.path)?),
            Field::named(c"debug", env.string(&entry.debug)?),
        ])
    })
});

/// A limit of `readXmlInvoice()`: a number of at least 0, or Infinity.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the conversion saturates, and Infinity lifts the limit"
)]
fn invoice_limit(value: f64) -> usize {
    value as usize
}

/// The four limits of `readXmlInvoice()` from the argument `first` on.
fn invoice_limits<'js, const N: usize>(
    env: &Env<'js>,
    args: &js::Args<'js, N>,
    first: usize,
) -> Result<crate::invoice::Limits> {
    let limit = |index: usize| {
        env.read_double(args.required(first + index)?)
            .map(invoice_limit)
    };
    Ok(crate::invoice::Limits {
        input_bytes: limit(0)?,
        depth: limit(1)?,
        elements: limit(2)?,
        attributes: limit(3)?,
    })
}

/// The JSON that `run` makes of an invoice's XML, a string or bytes, with
/// the arguments of `readXmlInvoice()` and `validateXmlInvoice()`.
fn invoice_json<'js>(
    env: &mut Env<'js>,
    args: &js::Args<'js, 6>,
    run: fn(crate::invoice::Source<'_>, &crate::invoice::Limits) -> String,
) -> Result<Value<'js>> {
    use crate::invoice::Source;
    let limits = invoice_limits(env, args, 2)?;
    let json = if env.read_bool(args.required(1)?)? {
        let text = env.read_string(args.required(0)?)?;
        guarded(|| Ok(run(Source::Text(&text), &limits)))?
    } else {
        let bytes = env.inspect_bytes(args.required(0)?)?;
        let bytes = env.snapshot_shared(bytes)?;
        let view = env.bytes().view(bytes)?;
        guarded(|| Ok(run(Source::Bytes(view), &limits)))?
    };
    env.string(&json)
}

// The JSON of the reading of an invoice's XML, a string or bytes.
callback!(ReadXmlInvoice, 6, |env, args| {
    invoice_json(env, &args, |source, limits| {
        crate::invoice::read(source, limits).to_json()
    })
});

// The JSON of the validation of an invoice's XML, a string or bytes.
callback!(ValidateXmlInvoice, 6, |env, args| {
    invoice_json(env, &args, |source, limits| {
        crate::invoice::validate(source, limits).to_json()
    })
});

// The same validation of an XML string on the engine's threads.
callback!(ValidateXmlInvoiceAsync, 6, |env, args| {
    let xml = args.required(0)?;
    let limits = invoice_limits(env, &args, 1)?;
    let cancel = cancel(env, args.arg(5))?;
    let xml = env.read_string(xml)?;
    env.unwrap::<NativeEngine>(args.this)?
        .validate_xml_invoice(env, xml, limits, cancel)
});

/// Defines the module's classes and functions on its `exports` object.
pub(super) fn module<'js>(env: &Env<'js>, exports: Value<'js>) -> Result<Value<'js>> {
    let cancel = env.class(
        c"NativeCancelToken",
        Callback::new(NewCancel),
        &[
            Field::method(c"cancel", CancelRender),
            Field::getter(c"cancelled", Cancelled),
        ],
    )?;
    let engine = env.class(
        c"NativeEngine",
        Callback::new(NewEngine),
        &[
            Field::method(c"close", Close),
            Field::getter(c"closed", IsClosed),
            Field::method(c"encryptPdf", EncryptPdf),
            Field::method(c"encryptPdfSync", EncryptPdfSync),
            Field::method(c"exportPages", ExportPages),
            Field::method(c"getInvoiceFile", GetInvoiceFile),
            Field::method(c"mergePdfs", MergePdfs),
            Field::method(c"registerFont", RegisterFont),
            Field::method(c"render", Render),
            Field::method(c"renderDetailed", RenderDetailed),
            Field::method(c"renderDetailedSync", RenderDetailedSync),
            Field::method(c"renderMarkup", RenderMarkup),
            Field::method(c"renderMarkupDetailed", RenderMarkupDetailed),
            Field::method(c"renderMarkupSync", RenderMarkupSync),
            #[cfg(feature = "live-preview")]
            Field::method(c"renderMarkupPreview", RenderMarkupPreview),
            #[cfg(feature = "live-preview")]
            Field::method(c"renderPreview", RenderPreview),
            Field::method(c"renderSync", RenderSync),
            Field::method(c"stats", Stats),
            Field::method(c"themeWarnings", ThemeWarnings),
            Field::getter(c"threads", Threads),
            Field::method(c"validateXmlInvoice", ValidateXmlInvoiceAsync),
        ],
    )?;
    let function = |name, callback| {
        env.function(name, callback)
            .map(|function| Field::named(name, function))
    };
    env.define(
        exports,
        &[
            Field::named(c"NativeCancelToken", cancel),
            Field::named(c"NativeEngine", engine),
            function(c"engineVersion", Callback::new(EngineVersion))?,
            function(c"irVersion", Callback::new(IrVersion))?,
            function(c"markupDebugPaths", Callback::new(MarkupDebugPaths))?,
            function(c"readXmlInvoice", Callback::new(ReadXmlInvoice))?,
            function(c"validateXmlInvoice", Callback::new(ValidateXmlInvoice))?,
        ],
    )?;
    Ok(exports)
}
