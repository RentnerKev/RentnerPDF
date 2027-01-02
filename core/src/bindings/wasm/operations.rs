//! Operation payloads for ABI version 1. This layer translates wire values
//! into the same inputs and options as the native engine.

use crate::ir::DataChannel;
use crate::{
    Engine, EngineOptions, Error, FontFallbackRule, InputFormat, InvoiceSearch, Limits, PageExport,
    PageSelection, PdfEncryption, PdfMerge, Permissions, ProgressSink, RenderInput, RenderOutput,
    ThemeStylesheet,
};

use super::abi::{buffer_length, read_buffer, report_progress};
use super::wire::{Reader, ResultParts, Writer, allocation_failed, invalid};

pub(super) fn version(request: &[u8], out: &mut Writer) -> Result<(), Error> {
    Reader::new(request).finish()?;
    out.str(crate::engine_version())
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
        options.limits.set_by_name(name, value)?;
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

fn read_font(limits: &Limits, source_index: u32, font_index: usize) -> Result<Vec<u8>, Error> {
    let len = buffer_length(source_index)?;
    limits.check_font_size(len as usize, font_index)?;
    read_buffer(source_index, len)
}

pub(super) fn register_font(engine: &Engine, request: &[u8]) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let is_default = input.bool()?;
    input.finish()?;

    let font = read_font(engine.limits(), 0, engine.fonts().faces().len())?;
    if is_default {
        engine.register_default_font(font)?;
    } else {
        engine.register_font(font)?;
    }
    Ok(())
}

pub(super) fn render(
    engine: &Engine,
    request: &[u8],
    format: InputFormat,
    detailed: bool,
    result: &mut ResultParts,
) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let (lengths, channel) = render_fields(&mut input, format)?;
    input.finish()?;

    let input = read_render_input(engine.limits(), &lengths, format, channel)?;
    if !detailed {
        result.pdf = engine.render(input)?;
        return Ok(());
    }

    report(engine.render_detailed(input)?, result)
}

/// The PDF and what the render reports about it.
fn report(output: RenderOutput, result: &mut ResultParts) -> Result<(), Error> {
    result.pdf = output.pdf;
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
    // Optional tail on the v1 report. Readers of the original report stop
    // after the wrap diagnostics.
    out.count(output.image_diagnostics.len())?;
    for image in &output.image_diagnostics {
        let (dpi_x, dpi_y) = image.effective_dpi();
        out.count(image.page_index)?;
        out.str(&image.path)?;
        out.u32(image.width_px)?;
        out.u32(image.height_px)?;
        out.f64(dpi_x)?;
        out.f64(dpi_y)?;
        out.count(image.embedded_bytes)?;
        out.str(image.embedding.as_str())?;
    }
    Ok(())
}

/// The draw list or PDF of a live preview, in the place of a PDF, with the
/// report of a detailed render. The preview request follows the fields of a
/// render.
#[cfg(feature = "live-preview")]
pub(super) fn render_preview(
    engine: &Engine,
    request: &[u8],
    format: InputFormat,
    result: &mut ResultParts,
) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let (lengths, channel) = render_fields(&mut input, format)?;
    let request = input.str()?;
    input.finish()?;
    let input = read_render_input(engine.limits(), &lengths, format, channel)?;
    report(engine.render_preview_detailed(input, request)?, result)
}

/// Exports pages of the PDF in buffer 0. The request lists the first page,
/// the last page and the rotation of every entry.
pub(super) fn export_pages(
    engine: &Engine,
    request: &[u8],
    result: &mut ResultParts,
) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let pages = input.list(12, |entry| {
        Ok(PageSelection::from_parts(
            entry.u32()?,
            entry.u32()?,
            entry.u32()?,
        ))
    })?;
    input.finish()?;

    let len = buffer_length(0)?;
    crate::page_export::check_size(len as usize, engine.limits())?;
    result.pdf = engine.export_pages(PageExport::new(read_buffer(0, len)?, pages))?;
    Ok(())
}

/// Merges the PDFs in the first buffers. The request has their number and the
/// numbers of [`PdfMerge::from_numbers`].
pub(super) fn merge_pdfs(
    engine: &Engine,
    request: &[u8],
    result: &mut ResultParts,
) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let count = input.u32()?;
    let parts = input.list(4, Reader::u32)?;
    input.finish()?;

    let lengths = (0..count)
        .map(buffer_length)
        .collect::<Result<Vec<_>, _>>()?;
    let size = lengths.iter().map(|&len| len as usize);
    crate::page_export::check_size(size.fold(0, usize::saturating_add), engine.limits())?;
    let sources = (0..count).zip(lengths);
    let sources = sources.map(|(index, len)| read_buffer(index, len));
    let merge = PdfMerge::from_numbers(sources.collect::<Result<_, _>>()?, &parts)?;
    result.pdf = engine.merge_pdfs(merge)?;
    Ok(())
}

/// Protects the PDF in buffer 0 with the random seed in buffer 1. The request
/// has the user password, the owner password and the permissions.
pub(super) fn encrypt_pdf(
    engine: &Engine,
    request: &[u8],
    result: &mut ResultParts,
) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let user = input.string()?;
    let owner = input.string()?;
    let permissions = Permissions::from_bits(input.u32()?);
    input.finish()?;

    let source = read_buffer(0, buffer_length(0)?)?;
    let seed = read_buffer(1, buffer_length(1)?)?
        .try_into()
        .map_err(|_| invalid("the seed must have 32 bytes"))?;
    let encryption = PdfEncryption::new(source, user, owner, seed).with_permissions(permissions);
    result.pdf = engine.encrypt_pdf(encryption)?;
    Ok(())
}

/// The dictionary in buffer 0 for the line breaks of one script, for all
/// engines.
#[cfg(any(test, not(feature = "line-break-dictionaries")))]
pub(super) fn supply_dictionary(request: &[u8]) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let slot = input.u32()?;
    input.finish()?;
    let file = read_buffer(0, buffer_length(0)?)?;
    crate::text::dictionaries::supply(slot, &file)
        .ok_or_else(|| Error::new(crate::ErrorCode::Internal, "the file holds no dictionary"))
}

/// The invoice of the PDF in buffer 0: its name in the metadata, absent
/// without an invoice, and its XML as the result's bytes.
pub(super) fn invoice_file(
    engine: &Engine,
    request: &[u8],
    result: &mut ResultParts,
) -> Result<(), Error> {
    Reader::new(request).finish()?;
    let len = buffer_length(0)?;
    crate::page_export::check_size(len as usize, engine.limits())?;
    let file = engine.invoice_file(InvoiceSearch::new(read_buffer(0, len)?))?;
    result
        .metadata
        .optional_str(file.as_ref().map(|file| file.name.as_str()))?;
    result.pdf = file.map(|file| file.xml).unwrap_or_default();
    Ok(())
}

/// The lengths of the document and all its assets in index order. Markup
/// also supplies the optional text, ends and value buffer indices.
fn render_fields(
    input: &mut Reader<'_>,
    format: InputFormat,
) -> Result<(Vec<u32>, Option<DataChannel>), Error> {
    let lengths = input.list(4, Reader::u32)?;
    let channel = if matches!(format, InputFormat::Markup) {
        input.option(markup_channel)?
    } else {
        None
    };
    Ok((lengths, channel))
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
    // Renders report to the host, which passes the reports on when the call
    // has a progress callback.
    let input = RenderInput::owned(bytes, format)
        .with_assets(assets)
        .with_progress(ProgressSink::new(report_progress));
    Ok(match channel {
        Some(channel) => input.with_channel(channel),
        None => input,
    })
}

pub(super) fn debug_paths(request: &[u8], out: &mut Writer) -> Result<(), Error> {
    let mut input = Reader::new(request);
    let length = input.u32()?;
    input.finish()?;

    // The host checked the length against the engine's input limit. The
    // engine's other limits may exceed the defaults too; the markup builder
    // still bounds the element depth.
    let markup = read_buffer(0, length)?;
    let paths = crate::markup::debug_paths(&markup, &Limits::unlimited());
    out.count(paths.len())?;
    for entry in paths {
        out.str(&entry.path)?;
        out.str(&entry.debug)?;
    }
    Ok(())
}

pub(super) fn stats(engine: &Engine, request: &[u8], out: &mut Writer) -> Result<(), Error> {
    Reader::new(request).finish()?;
    let stats = engine.stats();
    for value in [
        stats.shaped_runs as f64,
        stats.shaped_run_hits as f64,
        stats.shaped_run_misses as f64,
        stats.image_cache_bytes as f64,
        stats.renders_active as f64,
        stats.renders_queued as f64,
    ] {
        out.f64(value)?;
    }
    Ok(())
}

pub(super) fn theme_warnings(
    engine: &Engine,
    request: &[u8],
    out: &mut Writer,
) -> Result<(), Error> {
    Reader::new(request).finish()?;
    out.warnings(engine.theme_warnings())
}
