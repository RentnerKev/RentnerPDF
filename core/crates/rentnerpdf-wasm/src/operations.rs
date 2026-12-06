//! Operation payloads for ABI version 1. This layer translates wire values
//! into the same inputs and options as the native engine.

use rentnerpdf::ir::DataChannel;
use rentnerpdf::{
    Engine, EngineOptions, Error, FontFallbackRule, InputFormat, Limits, RenderInput,
    ThemeStylesheet,
};

use crate::abi::{buffer_length, read_buffer};
use crate::wire::{Reader, ResultParts, allocation_failed, invalid};

pub(super) fn version(request: &[u8]) -> Result<ResultParts, Error> {
    Reader::new(request).finish()?;
    let mut result = ResultParts::default();
    result.metadata.str(rentnerpdf::engine_version())?;
    Ok(result)
}

pub(super) fn create_engine(request: &[u8]) -> Result<Engine, Error> {
    // Strict mode, cache settings, limits, theme, fallback rules, font flags.
    let mut input = Reader::new(request);
    let mut options = EngineOptions {
        strict: input.bool()?,
        ..EngineOptions::default()
    };
    if let Some(bytes) = input.option(Reader::u32)? {
        options.cache.max_image_bytes = bytes as usize;
    }
    if let Some(runs) = input.option(Reader::u32)? {
        options.cache.max_shaped_runs = runs as usize;
    }

    // Read each limit in order so the first invalid entry wins.
    let count = input.list_len(12)?;
    for _ in 0..count {
        let name = input.str()?;
        let value = input.f64()?;
        set_limit(&mut options.limits, name, value)?;
    }

    options.theme.root_font_size = input.option(Reader::f64)?.map(|size| size as f32);
    options.theme.stylesheets = input.list(9, |entry| {
        Ok(ThemeStylesheet {
            css: entry.string()?,
            scopes: entry.list(4, Reader::string)?,
            source: entry.option(Reader::string)?,
        })
    })?;
    options.theme.variables = input.list(8, |entry| Ok((entry.string()?, entry.string()?)))?;
    options.font_fallback = input.list(9, |entry| {
        Ok(FontFallbackRule {
            script: entry.string()?,
            families: entry.list(4, Reader::string)?,
            language: entry.option(Reader::string)?,
        })
    })?;
    let defaults = input.list(1, Reader::bool)?;
    input.finish()?;

    let limits = options.limits;
    let fonts = defaults.into_iter().enumerate().map(|(index, is_default)| {
        let bytes = read_font(&limits, index as u32, index)?;
        Ok((bytes, is_default))
    });
    Engine::new_with_fonts(options, fonts)
}

fn set_limit(limits: &mut Limits, name: &str, value: f64) -> Result<(), Error> {
    let target = match name {
        "maxInputBytes" => &mut limits.max_input_bytes,
        "maxPages" => &mut limits.max_pages,
        "maxNodes" => &mut limits.max_nodes,
        "maxDepth" => &mut limits.max_depth,
        "maxClassNameBytes" => &mut limits.max_class_name_bytes,
        "maxClasses" => &mut limits.max_classes,
        "maxAssetBytes" => &mut limits.max_asset_bytes,
        "maxSvgElements" => &mut limits.max_svg_elements,
        "maxTextBytes" => &mut limits.max_text_bytes,
        "maxFontBytes" => &mut limits.max_font_bytes,
        "maxImagePixels" => {
            limits.max_image_pixels = limit_u64(value)?;
            return Ok(());
        }
        "maxTotalImagePixels" => {
            limits.max_total_image_pixels = limit_u64(value)?;
            return Ok(());
        }
        "maxLetterheadParseBytes" => {
            limits.max_letterhead_parse_bytes = limit_u64(value)?;
            return Ok(());
        }
        _ => return Err(invalid(format!("unknown limit {name}"))),
    };
    *target = limit_usize(value)?;
    Ok(())
}

fn invalid_limit() -> Error {
    invalid("a resource limit must be non-negative or Infinity")
}

// Finite values truncate and saturate below the unlimited sentinel.
fn limit_usize(value: f64) -> Result<usize, Error> {
    match value {
        f64::INFINITY => Ok(usize::MAX),
        value if value >= 0.0 => Ok((value as usize).min(usize::MAX - 1)),
        _ => Err(invalid_limit()),
    }
}

fn limit_u64(value: f64) -> Result<u64, Error> {
    match value {
        f64::INFINITY => Ok(u64::MAX),
        value if value >= 0.0 => Ok((value as u64).min(u64::MAX - 1)),
        _ => Err(invalid_limit()),
    }
}

fn read_font(limits: &Limits, source_index: u32, font_index: usize) -> Result<Vec<u8>, Error> {
    let len = buffer_length(source_index)?;
    limits.check_font_size(len as usize, font_index)?;
    read_buffer(source_index, len)
}

pub(super) fn register_font(engine: &Engine, request: &[u8]) -> Result<ResultParts, Error> {
    let mut input = Reader::new(request);
    let is_default = input.bool()?;
    input.finish()?;

    let font = read_font(engine.limits(), 0, engine.fonts().faces().len())?;
    if is_default {
        engine.register_default_font(font)?;
    } else {
        engine.register_font(font)?;
    }
    Ok(ResultParts::default())
}

pub(super) fn render(
    engine: &Engine,
    request: &[u8],
    format: InputFormat,
    detailed: bool,
) -> Result<ResultParts, Error> {
    let mut input = Reader::new(request);
    // The document is followed by all assets in index order. Markup also
    // supplies the optional text, ends and value buffer indices.
    let lengths = input.list(4, Reader::u32)?;
    let channel = if matches!(format, InputFormat::Markup) {
        input.option(markup_channel)?
    } else {
        None
    };
    input.finish()?;

    let input = read_render_input(engine.limits(), &lengths, format, channel)?;
    if !detailed {
        return Ok(ResultParts {
            pdf: engine.render(input)?,
            ..ResultParts::default()
        });
    }

    let output = engine.render_detailed(input)?;
    let mut result = ResultParts {
        pdf: output.pdf,
        ..ResultParts::default()
    };
    let out = &mut result.metadata;
    out.u32(u32::try_from(output.page_count).unwrap_or(u32::MAX))?;
    out.warnings(&output.warnings)?;
    out.count(output.diagnostics.len())?;
    for diagnostic in &output.diagnostics {
        out.u32(u32::try_from(diagnostic.page_index()).unwrap_or(u32::MAX))?;
        out.str(diagnostic.path())?;
        out.str(diagnostic.reason().as_str())?;
        out.str(diagnostic.message())?;
    }
    Ok(result)
}

fn markup_channel(input: &mut Reader<'_>) -> Result<DataChannel, Error> {
    if input.u32()? != 3 {
        return Err(invalid("the channel must have three index fields"));
    }
    let index = |value: f64, key: &str| match value {
        -1.0 => Ok(None),
        value if value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value) => {
            Ok(Some(value as u32))
        }
        _ => Err(invalid(format!("channel.{key} must be an asset index"))),
    };
    Ok(DataChannel {
        text: index(input.f64()?, "text")?,
        ends: index(input.f64()?, "ends")?,
        values: index(input.f64()?, "values")?,
    })
}

fn read_render_input(
    limits: &Limits,
    lengths: &[u32],
    format: InputFormat,
    channel: Option<DataChannel>,
) -> Result<RenderInput<'static>, Error> {
    let Some((&input_length, asset_lengths)) = lengths.split_first() else {
        return Err(invalid("the render needs an input buffer"));
    };
    let length = |bytes: &u32| *bytes as usize;
    limits.check_input_sizes(input_length as usize, asset_lengths.iter().map(length))?;
    if let Some(channel) = &channel {
        channel.check_buffers(asset_lengths.len(), |index| {
            asset_lengths.get(index).map(length)
        })?;
    }

    let mut assets = Vec::new();
    assets
        .try_reserve_exact(asset_lengths.len())
        .map_err(|_| allocation_failed())?;
    let bytes = read_buffer(0, input_length)?;
    for (index, &len) in asset_lengths.iter().enumerate() {
        assets.push(read_buffer(index as u32 + 1, len)?);
    }
    let input = RenderInput::owned(bytes, format).with_assets(assets);
    Ok(match channel {
        Some(channel) => input.with_channel(channel),
        None => input,
    })
}

pub(super) fn debug_paths(request: &[u8]) -> Result<ResultParts, Error> {
    let mut input = Reader::new(request);
    let length = input.u32()?;
    input.finish()?;

    let limits = Limits::default();
    let mut result = ResultParts::default();
    if length as usize > limits.max_input_bytes {
        result.metadata.u32(0)?;
        return Ok(result);
    }
    let markup = read_buffer(0, length)?;
    let paths = rentnerpdf::markup::debug_paths(&markup, &limits);
    result.metadata.count(paths.len())?;
    for entry in paths {
        result.metadata.str(&entry.path)?;
        result.metadata.str(&entry.debug)?;
    }
    Ok(result)
}

pub(super) fn stats(engine: &Engine, request: &[u8]) -> Result<ResultParts, Error> {
    Reader::new(request).finish()?;
    let stats = engine.stats();
    let mut result = ResultParts::default();
    for value in [
        stats.shaped_runs as f64,
        stats.shaped_run_hits as f64,
        stats.shaped_run_misses as f64,
        stats.image_cache_bytes as f64,
        stats.renders_active as f64,
        stats.renders_queued as f64,
    ] {
        result.metadata.f64(value)?;
    }
    Ok(result)
}

pub(super) fn theme_warnings(engine: &Engine, request: &[u8]) -> Result<ResultParts, Error> {
    Reader::new(request).finish()?;
    let mut result = ResultParts::default();
    result.metadata.warnings(engine.theme_warnings())?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use rentnerpdf::ErrorCode;

    use super::{Limits, limit_u64, limit_usize, set_limit};

    #[test]
    fn invalid_resource_limits_are_rejected() {
        for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(
                limit_usize(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
            assert!(
                limit_u64(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
        }
    }

    #[test]
    fn valid_resource_limits_keep_their_existing_values() {
        let mut limits = Limits::default();
        for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
            assert!(set_limit(&mut limits, "maxPages", value).is_ok());
            assert_eq!(limits.max_pages, expected);
            assert!(set_limit(&mut limits, "maxImagePixels", value).is_ok());
            assert_eq!(limits.max_image_pixels, expected as u64);
        }
        assert!(set_limit(&mut limits, "maxPages", f64::MAX).is_ok());
        assert_eq!(limits.max_pages, usize::MAX - 1);
        assert!(set_limit(&mut limits, "maxImagePixels", f64::MAX).is_ok());
        assert_eq!(limits.max_image_pixels, u64::MAX - 1);
        assert!(set_limit(&mut limits, "maxPages", f64::INFINITY).is_ok());
        assert_eq!(limits.max_pages, usize::MAX);
        assert!(set_limit(&mut limits, "maxImagePixels", f64::INFINITY).is_ok());
        assert_eq!(limits.max_image_pixels, u64::MAX);
    }
}
