use std::ffi::CStr;
use std::num::NonZeroUsize;

use crate::{
    EngineOptions, ErrorCode, FontFallbackRule, Limits, ThemeOptions, ThemeStylesheet, Threads,
};

use super::js::{Env, Result, Value};

/// More threads than this are a mistake, as `createEngine` says.
const MAX_THREADS: u32 = 1024;

fn optional<'js, T>(
    env: &Env<'js>,
    object: Value<'js>,
    key: &CStr,
    read: impl FnOnce(Value<'js>) -> Result<T>,
) -> Result<Option<T>> {
    env.optional(Some(env.get(object, key)?))?
        .map(read)
        .transpose()
}

/// `number` if it is an integer from 0 to `max`. Node-API's own
/// conversion to `u32` would wrap negative, fractional, NaN and larger
/// numbers instead (`-1` to 4294967295, NaN to 0).
pub(super) fn integer(number: f64, max: u32) -> Option<u32> {
    (number.fract() == 0.0 && (0.0..=f64::from(max)).contains(&number)).then_some(number as u32)
}

/// Reads the number option `key` as an integer from 0 to `max`; `message`
/// describes the values it takes.
fn integer_option<'js>(
    env: &Env<'js>,
    object: Value<'js>,
    key: &CStr,
    max: u32,
    message: impl FnOnce(f64) -> String,
) -> Result<Option<u32>> {
    optional(env, object, key, |value| {
        let number = env.read_double(value)?;
        integer(number, max)
            .ok_or_else(|| crate::Error::new(ErrorCode::InvalidDocument, message(number)).into())
    })
}

pub(super) fn channel<'js>(
    env: &Env<'js>,
    value: Option<Value<'js>>,
) -> Result<Option<crate::ir::DataChannel>> {
    // The same check and error as the WebAssembly binding's channel.
    let index = |object, key: &CStr, name: &str| {
        integer_option(env, object, key, u32::MAX, |_| {
            format!("channel.{name} must be an asset index")
        })
    };
    env.optional(value)?
        .map(|value| {
            Ok(crate::ir::DataChannel {
                text: index(value, c"text", "text")?,
                ends: index(value, c"ends", "ends")?,
                values: index(value, c"values", "values")?,
            })
        })
        .transpose()
}

pub(super) fn engine<'js>(env: &Env<'js>, value: Option<Value<'js>>) -> Result<EngineOptions> {
    let mut defaults = EngineOptions::default();
    let Some(value) = env.optional(value)? else {
        return Ok(defaults);
    };
    if let Some(strict) = optional(env, value, c"strict", |v| env.read_bool(v))? {
        defaults.strict = strict;
    }
    // The bounds and messages of `createEngine`, which checks these first.
    let cache_size = |key: &CStr, name: &str| {
        integer_option(env, value, key, u32::MAX, |number| {
            format!(
                "{name} must be an integer from 0 to {}; got {number}",
                u32::MAX
            )
        })
    };
    if let Some(bytes) = cache_size(c"imageCacheBytes", "imageCacheBytes")? {
        defaults.cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
    }
    if let Some(runs) = cache_size(c"shapedRunsMax", "shapedRunsMax")? {
        defaults.cache.max_shaped_runs = usize::try_from(runs).unwrap_or(usize::MAX);
    }
    // `0` stands for one thread per core.
    if let Some(threads) = integer_option(env, value, c"threads", MAX_THREADS, |number| {
        format!("threads must be an integer from 0 to {MAX_THREADS}; got {number}")
    })?
    .and_then(|threads| usize::try_from(threads).ok())
    .and_then(NonZeroUsize::new)
    {
        defaults.threads = Threads::Count(threads);
    }
    if let Some(limits) = optional(env, value, c"limits", |v| read_limits(env, v))? {
        defaults.limits = limits;
    }
    if let Some(rules) = optional(env, value, c"fontFallback", |rules| {
        env.read_array(rules, |rule| {
            Ok(FontFallbackRule {
                script: env.read_string(env.get(rule, c"script")?)?,
                language: optional(env, rule, c"language", |v| env.read_string(v))?,
                families: strings(env, env.get(rule, c"families")?)?,
            })
        })
    })? {
        defaults.font_fallback = rules;
    }
    if let Some(theme) = optional(env, value, c"theme", |v| read_theme(env, v))? {
        defaults.theme = theme;
    }
    Ok(defaults)
}

fn strings<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Vec<String>> {
    env.read_array(value, |value| env.read_string(value))
}

fn read_theme<'js>(env: &Env<'js>, value: Value<'js>) -> Result<ThemeOptions> {
    let stylesheets = env.read_array(env.get(value, c"stylesheets")?, |stylesheet| {
        Ok(ThemeStylesheet {
            css: env.read_string(env.get(stylesheet, c"css")?)?,
            scopes: strings(env, env.get(stylesheet, c"scopes")?)?,
            source: optional(env, stylesheet, c"source", |v| env.read_string(v))?,
        })
    })?;
    let variables = env.read_array(env.get(value, c"variables")?, |variable| {
        Ok((
            env.read_string(env.get(variable, c"name")?)?,
            env.read_string(env.get(variable, c"value")?)?,
        ))
    })?;
    Ok(ThemeOptions {
        stylesheets,
        variables,
        root_font_size: optional(env, value, c"rootFontSize", |v| env.read_double(v))?
            .map(|size| size as f32),
    })
}

/// Limit names in the order they are read, so the first invalid entry wins.
const LIMITS: [&CStr; 13] = [
    c"maxInputBytes",
    c"maxPages",
    c"maxNodes",
    c"maxDepth",
    c"maxClassNameBytes",
    c"maxClasses",
    c"maxAssetBytes",
    c"maxImagePixels",
    c"maxTotalImagePixels",
    c"maxLetterheadParseBytes",
    c"maxSvgElements",
    c"maxTextBytes",
    c"maxFontBytes",
];

fn read_limits<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Limits> {
    let mut limits = Limits::default();
    for key in LIMITS {
        if let Some(limit) = optional(env, value, key, |v| env.read_double(v))? {
            // The names are ASCII literals, so `to_str` cannot fail.
            limits.set_by_name(key.to_str().unwrap_or_default(), limit)?;
        }
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use super::integer;

    #[test]
    fn integer_options_are_not_wrapped_like_napi_uint32() {
        assert_eq!(integer(0.0, 1024), Some(0));
        assert_eq!(integer(-0.0, 1024), Some(0));
        assert_eq!(integer(1024.0, 1024), Some(1024));
        assert_eq!(integer(f64::from(u32::MAX), u32::MAX), Some(u32::MAX));
        for number in [
            -1.0,
            1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1025.0,
        ] {
            assert_eq!(integer(number, 1024), None, "{number}");
        }
        assert_eq!(integer(4_294_967_296.0, u32::MAX), None);
        assert_eq!(integer(5e9, u32::MAX), None);
    }
}
