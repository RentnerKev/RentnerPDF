//! Exports of the native JavaScript module.

use std::ptr;

use rentnerpdf::{CancelToken, Limits};

use crate::completion::OutputKind;
use crate::js::{self, Class, Env, Result, Value, getter, method};
use crate::{Format, Input, NativeEngine, guarded, options, raw, warnings};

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
        env.byte_len(value)?;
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
    env.byte_len(data)?;
    let assets = optional_bytes(env, args.arg(1))?;
    let format = if markup {
        Format::Markup(options::channel(env, args.arg(2))?)
    } else {
        Format::Json
    };
    Ok(Input {
        data,
        assets,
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
    let object = env.object()?;
    for (name, value) in [
        (c"shapedRuns", stats.shaped_runs as f64),
        (c"shapedRunHits", stats.shaped_run_hits as f64),
        (c"shapedRunMisses", stats.shaped_run_misses as f64),
        (c"imageCacheBytes", stats.image_cache_bytes as f64),
        (c"rendersActive", stats.renders_active as f64),
        (c"rendersQueued", stats.renders_queued as f64),
    ] {
        env.set(object, name, env.number(value)?)?;
    }
    Ok(object)
});

callback!(render_sync, 2, |env, args| {
    let input = input(env, &args, false)?;
    ENGINE.unwrap(env, args.this)?.render_sync(env, input)
});

callback!(render_markup_sync, 3, |env, args| {
    let input = input(env, &args, true)?;
    ENGINE.unwrap(env, args.this)?.render_sync(env, input)
});

callback!(render, 3, |env, args| {
    let input = input(env, &args, false)?;
    let cancel = cancel(env, args.arg(2))?;
    ENGINE
        .unwrap(env, args.this)?
        .render_async(env, input, cancel, OutputKind::Pdf)
});

callback!(render_detailed, 3, |env, args| {
    let input = input(env, &args, false)?;
    let cancel = cancel(env, args.arg(2))?;
    ENGINE
        .unwrap(env, args.this)?
        .render_async(env, input, cancel, OutputKind::Detailed)
});

callback!(render_markup, 4, |env, args| {
    let input = input(env, &args, true)?;
    let cancel = cancel(env, args.arg(3))?;
    ENGINE
        .unwrap(env, args.this)?
        .render_async(env, input, cancel, OutputKind::Pdf)
});

callback!(render_markup_detailed, 4, |env, args| {
    let input = input(env, &args, true)?;
    let cancel = cancel(env, args.arg(3))?;
    ENGINE
        .unwrap(env, args.this)?
        .render_async(env, input, cancel, OutputKind::Detailed)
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
    env.string(rentnerpdf::engine_version())
});

callback!(ir_version, 0, |env, _args| {
    env.number(f64::from(rentnerpdf::ir::IR_VERSION))
});

callback!(markup_debug_paths, 1, |env, args| {
    let markup = args.required(0)?;
    let limits = Limits::default();
    let entries = if env.byte_len(markup)? > limits.max_input_bytes {
        Vec::new()
    } else {
        let markup = env.snapshot_shared(markup)?;
        let view = env.bytes().view(markup)?;
        guarded(|| Ok(rentnerpdf::markup::debug_paths(view, &limits)))?
    };
    env.array(entries.iter(), |entry| {
        let object = env.object()?;
        env.set(object, c"path", env.string(&entry.path)?)?;
        env.set(object, c"debug", env.string(&entry.debug)?)?;
        Ok(object)
    })
});

#[unsafe(no_mangle)]
pub(crate) extern "C" fn node_api_module_get_api_version_v1() -> i32 {
    // Type tags are available from Node-API version 8.
    8
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn napi_register_module_v1(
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
            env.set(exports, c"NativeCancelToken", cancel)?;
            let engine = ENGINE.define(
                env,
                new_engine,
                &[
                    method(c"close", close),
                    getter(c"closed", is_closed),
                    method(c"registerFont", register_font),
                    method(c"render", render),
                    method(c"renderDetailed", render_detailed),
                    method(c"renderMarkup", render_markup),
                    method(c"renderMarkupDetailed", render_markup_detailed),
                    method(c"renderMarkupSync", render_markup_sync),
                    method(c"renderSync", render_sync),
                    method(c"stats", stats),
                    method(c"themeWarnings", theme_warnings),
                    getter(c"threads", threads),
                ],
            )?;
            env.set(exports, c"NativeEngine", engine)?;
            for (name, handler) in [
                (c"engineVersion", engine_version as raw::Callback),
                (c"irVersion", ir_version),
                (c"markupDebugPaths", markup_debug_paths),
            ] {
                env.set(exports, name, env.function(name, handler)?)?;
            }
            Ok(exports)
        })
    }
}
