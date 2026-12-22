//! Exports of the native JavaScript module.

use std::ptr;

use crate::{CancelToken, Error, ErrorCode, Limits, PageSelection};

use super::completion::OutputKind;
use super::js::{self, Class, Env, Field, Result, Value, getter, method};
use super::{Format, Input, NativeEngine, guarded, options, raw, warnings};

// SAFETY: Each tag is used only for the corresponding wrapped Rust type.
static ENGINE: Class<NativeEngine> = unsafe {
    Class::new(
        c"NativeEngine",
        0x383c_a205_d61b_4b70,
        0x9924_776c_ba87_4d9b,
    )
};
static CANCEL_TOKEN: Class<CancelToken> = unsafe {
    Class::new(
        c"NativeCancelToken",
        0xbbae_760e_28f1_4383,
        0x849e_fa2a_10c2_5d07,
    )
};

// The host supplies the handles. Every callback goes through the scope and
// panic guard before reading arguments or returning a JavaScript value.
macro_rules! callback {
    ($name:ident, $count:literal, |$env:ident, $args:ident| $body:block) => {
        unsafe extern "C" fn $name(env: raw::Env, info: raw::CallbackInfo) -> raw::Value {
            // SAFETY: Node-API invokes this function with its active scope and callback info.
            unsafe { js::invoke::<$count>(env, info, |$env, $args| $body) }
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
            CANCEL_TOKEN
                .unwrap(env, value)
                .map(|token| (*token).clone())
        })
        .transpose()
}

callback!(new_engine, 3, |env, args| {
    args.construct(env)?;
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
    ENGINE.wrap(env, args.this, engine)?;
    Ok(args.this)
});

callback!(register_font, 1, |env, args| {
    let font = args.required(0)?;
    ENGINE.unwrap(env, args.this)?.register_font(env, font)?;
    env.undefined()
});

callback!(close, 0, |env, args| {
    ENGINE.unwrap(env, args.this)?.close();
    env.undefined()
});

callback!(is_closed, 0, |env, args| {
    env.boolean(ENGINE.unwrap(env, args.this)?.closed())
});

callback!(theme_warnings, 0, |env, args| {
    let open = ENGINE.unwrap(env, args.this)?.open()?;
    warnings(env, open.engine.theme_warnings())
});

callback!(threads, 0, |env, args| {
    let open = ENGINE.unwrap(env, args.this)?.open()?;
    env.number(f64::from(
        u32::try_from(open.engine.threads()).unwrap_or(u32::MAX),
    ))
});

callback!(stats, 0, |env, args| {
    let open = ENGINE.unwrap(env, args.this)?.open()?;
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

callback!(render_sync, 2, |env, args| {
    let input = input(env, &args, false)?;
    ENGINE.unwrap(env, args.this)?.render_sync(env, input)
});

callback!(render_markup_sync, 3, |env, args| {
    let input = input(env, &args, true)?;
    ENGINE.unwrap(env, args.this)?.render_sync(env, input)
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
    ENGINE
        .unwrap(env, args.this)?
        .render_async(env, input, cancel, progress, kind)
}

callback!(render, 4, |env, args| {
    render_async_call(env, &args, false, OutputKind::Pdf)
});

callback!(render_detailed, 4, |env, args| {
    render_async_call(env, &args, false, OutputKind::Detailed)
});

callback!(render_markup, 5, |env, args| {
    render_async_call(env, &args, true, OutputKind::Pdf)
});

callback!(render_markup_detailed, 5, |env, args| {
    render_async_call(env, &args, true, OutputKind::Detailed)
});

// The draw list or PDF of a live preview. The request comes before the token.
#[cfg(feature = "live-preview")]
callback!(render_preview, 5, |env, args| {
    let request = env.read_string(args.required(2)?)?;
    render_async_call(env, &args, false, OutputKind::Preview(request))
});

#[cfg(feature = "live-preview")]
callback!(render_markup_preview, 6, |env, args| {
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

callback!(export_pages, 3, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let pages = page_selections(env, args.required(1)?)?;
    let cancel = cancel(env, args.arg(2))?;
    let source = env.inspect_bytes(source)?;
    ENGINE
        .unwrap(env, args.this)?
        .export_pages(env, source, pages, cancel)
});

callback!(merge_pdfs, 3, |env, args| {
    let sources = byte_array(env, args.required(0)?)?;
    let parts = page_numbers(env, args.required(1)?)?;
    let cancel = cancel(env, args.arg(2))?;
    let sources = sources
        .into_iter()
        .map(|source| env.inspect_bytes(source))
        .collect::<Result<_>>()?;
    ENGINE
        .unwrap(env, args.this)?
        .merge_pdfs(env, sources, &parts, cancel)
});

callback!(get_invoice_file, 2, |env, args| {
    let source = args.required(0)?;
    env.require_byte_kind(source)?;
    let cancel = cancel(env, args.arg(1))?;
    let source = env.inspect_bytes(source)?;
    ENGINE
        .unwrap(env, args.this)?
        .invoice_file(env, source, cancel)
});

callback!(new_cancel, 0, |env, args| {
    args.construct(env)?;
    CANCEL_TOKEN.wrap(env, args.this, CancelToken::default())?;
    Ok(args.this)
});

callback!(cancel_render, 0, |env, args| {
    CANCEL_TOKEN.unwrap(env, args.this)?.cancel();
    env.undefined()
});

callback!(cancelled, 0, |env, args| {
    env.boolean(CANCEL_TOKEN.unwrap(env, args.this)?.is_cancelled())
});

callback!(engine_version, 0, |env, _args| {
    env.string(crate::engine_version())
});

callback!(ir_version, 0, |env, _args| {
    env.number(f64::from(crate::ir::IR_VERSION))
});

callback!(markup_debug_paths, 1, |env, args| {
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
callback!(read_xml_invoice, 6, |env, args| {
    invoice_json(env, &args, |source, limits| {
        crate::invoice::read(source, limits).to_json()
    })
});

// The JSON of the validation of an invoice's XML, a string or bytes.
callback!(validate_xml_invoice, 6, |env, args| {
    invoice_json(env, &args, |source, limits| {
        crate::invoice::validate(source, limits).to_json()
    })
});

// The same validation of an XML string on the engine's render threads.
callback!(validate_xml_invoice_async, 6, |env, args| {
    let xml = args.required(0)?;
    let limits = invoice_limits(env, &args, 1)?;
    let cancel = cancel(env, args.arg(5))?;
    let xml = env.read_string(xml)?;
    ENGINE
        .unwrap(env, args.this)?
        .validate_xml_invoice(env, xml, limits, cancel)
});

#[unsafe(no_mangle)]
pub(super) extern "C" fn node_api_module_get_api_version_v1() -> i32 {
    // Type tags are available from Node-API version 8.
    8
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn napi_register_module_v1(
    env: raw::Env,
    exports: raw::Value,
) -> raw::Value {
    if let Err(error) = raw::load() {
        // SAFETY: Node supplied the environment for this registration.
        unsafe { raw::throw_load_error(env, error) };
        return ptr::null_mut();
    }
    // SAFETY: Node supplied both handles in the same scope.
    unsafe {
        js::scoped(env, |env| {
            let exports = Value::from_raw(exports);
            let cancel = CANCEL_TOKEN.define(
                env,
                new_cancel,
                &[
                    method(c"cancel", cancel_render),
                    getter(c"cancelled", cancelled),
                ],
            )?;
            let engine = ENGINE.define(
                env,
                new_engine,
                &[
                    method(c"close", close),
                    getter(c"closed", is_closed),
                    method(c"exportPages", export_pages),
                    method(c"getInvoiceFile", get_invoice_file),
                    method(c"mergePdfs", merge_pdfs),
                    method(c"registerFont", register_font),
                    method(c"render", render),
                    method(c"renderDetailed", render_detailed),
                    method(c"renderMarkup", render_markup),
                    method(c"renderMarkupDetailed", render_markup_detailed),
                    method(c"renderMarkupSync", render_markup_sync),
                    #[cfg(feature = "live-preview")]
                    method(c"renderMarkupPreview", render_markup_preview),
                    #[cfg(feature = "live-preview")]
                    method(c"renderPreview", render_preview),
                    method(c"renderSync", render_sync),
                    method(c"stats", stats),
                    method(c"themeWarnings", theme_warnings),
                    getter(c"threads", threads),
                    method(c"validateXmlInvoice", validate_xml_invoice_async),
                ],
            )?;
            env.define(
                exports,
                &[
                    Field::named(c"NativeCancelToken", cancel),
                    Field::named(c"NativeEngine", engine),
                    Field::named(
                        c"engineVersion",
                        env.function(c"engineVersion", engine_version)?,
                    ),
                    Field::named(c"irVersion", env.function(c"irVersion", ir_version)?),
                    Field::named(
                        c"markupDebugPaths",
                        env.function(c"markupDebugPaths", markup_debug_paths)?,
                    ),
                    Field::named(
                        c"readXmlInvoice",
                        env.function(c"readXmlInvoice", read_xml_invoice)?,
                    ),
                    Field::named(
                        c"validateXmlInvoice",
                        env.function(c"validateXmlInvoice", validate_xml_invoice)?,
                    ),
                ],
            )?;
            Ok(exports)
        })
    }
}
