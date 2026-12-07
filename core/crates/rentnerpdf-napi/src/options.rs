use std::ffi::CStr;
use std::num::NonZeroUsize;

use rentnerpdf::{EngineOptions, FontFallbackRule, Limits, ThemeOptions, ThemeStylesheet, Threads};

use crate::js::{Env, Result, Value};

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

pub(super) fn channel<'js>(
    env: &Env<'js>,
    value: Option<Value<'js>>,
) -> Result<Option<rentnerpdf::ir::DataChannel>> {
    env.optional(value)?
        .map(|value| {
            Ok(rentnerpdf::ir::DataChannel {
                text: optional(env, value, c"text", |v| env.read_u32(v))?,
                ends: optional(env, value, c"ends", |v| env.read_u32(v))?,
                values: optional(env, value, c"values", |v| env.read_u32(v))?,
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
    if let Some(bytes) = optional(env, value, c"imageCacheBytes", |v| env.read_u32(v))? {
        defaults.cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
    }
    if let Some(runs) = optional(env, value, c"shapedRunsMax", |v| env.read_u32(v))? {
        defaults.cache.max_shaped_runs = usize::try_from(runs).unwrap_or(usize::MAX);
    }
    if let Some(threads) = optional(env, value, c"threads", |v| env.read_u32(v))?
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
