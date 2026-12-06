use std::ffi::CStr;
use std::num::NonZeroUsize;

use rentnerpdf::{
    EngineOptions, ErrorCode, FontFallbackRule, Limits, ThemeOptions, ThemeStylesheet, Threads,
};

use crate::EngineResult;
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

fn read_limits<'js>(env: &Env<'js>, value: Value<'js>) -> Result<Limits> {
    let defaults = Limits::default();
    let read = |key| optional(env, value, key, |v| env.read_double(v));
    Ok(Limits {
        max_input_bytes: limit_usize(read(c"maxInputBytes")?, defaults.max_input_bytes)?,
        max_pages: limit_usize(read(c"maxPages")?, defaults.max_pages)?,
        max_nodes: limit_usize(read(c"maxNodes")?, defaults.max_nodes)?,
        max_depth: limit_usize(read(c"maxDepth")?, defaults.max_depth)?,
        max_class_name_bytes: limit_usize(
            read(c"maxClassNameBytes")?,
            defaults.max_class_name_bytes,
        )?,
        max_classes: limit_usize(read(c"maxClasses")?, defaults.max_classes)?,
        max_asset_bytes: limit_usize(read(c"maxAssetBytes")?, defaults.max_asset_bytes)?,
        max_image_pixels: limit_u64(read(c"maxImagePixels")?, defaults.max_image_pixels)?,
        max_total_image_pixels: limit_u64(
            read(c"maxTotalImagePixels")?,
            defaults.max_total_image_pixels,
        )?,
        max_letterhead_parse_bytes: limit_u64(
            read(c"maxLetterheadParseBytes")?,
            defaults.max_letterhead_parse_bytes,
        )?,
        max_svg_elements: limit_usize(read(c"maxSvgElements")?, defaults.max_svg_elements)?,
        max_text_bytes: limit_usize(read(c"maxTextBytes")?, defaults.max_text_bytes)?,
        max_font_bytes: limit_usize(read(c"maxFontBytes")?, defaults.max_font_bytes)?,
    })
}

fn invalid_limit() -> rentnerpdf::Error {
    rentnerpdf::Error::new(
        ErrorCode::InvalidDocument,
        "a resource limit must be non-negative or Infinity",
    )
}

/// Finite values truncate and saturate below the unlimited sentinel.
fn limit_usize(value: Option<f64>, default: usize) -> EngineResult<usize> {
    match value {
        Some(f64::INFINITY) => Ok(usize::MAX),
        Some(value) if value >= 0.0 => Ok((value as usize).min(usize::MAX - 1)),
        Some(_) => Err(invalid_limit()),
        None => Ok(default),
    }
}

fn limit_u64(value: Option<f64>, default: u64) -> EngineResult<u64> {
    match value {
        Some(f64::INFINITY) => Ok(u64::MAX),
        Some(value) if value >= 0.0 => Ok((value as u64).min(u64::MAX - 1)),
        Some(_) => Err(invalid_limit()),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_resource_limits_are_rejected() {
        for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(
                limit_usize(Some(value), 7).is_err_and(|e| e.code() == ErrorCode::InvalidDocument)
            );
            assert!(
                limit_u64(Some(value), 7).is_err_and(|e| e.code() == ErrorCode::InvalidDocument)
            );
        }
    }

    #[test]
    fn valid_resource_limits_keep_their_existing_values() {
        assert_eq!(limit_usize(None, 7).ok(), Some(7));
        assert_eq!(limit_u64(None, 7).ok(), Some(7));
        for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
            assert_eq!(limit_usize(Some(value), 7).ok(), Some(expected));
            assert_eq!(limit_u64(Some(value), 7).ok(), Some(expected as u64));
        }
        assert_eq!(limit_usize(Some(f64::MAX), 7).ok(), Some(usize::MAX - 1));
        assert_eq!(limit_u64(Some(f64::MAX), 7).ok(), Some(u64::MAX - 1));
        assert_eq!(limit_usize(Some(f64::INFINITY), 7).ok(), Some(usize::MAX));
        assert_eq!(limit_u64(Some(f64::INFINITY), 7).ok(), Some(u64::MAX));
    }
}
