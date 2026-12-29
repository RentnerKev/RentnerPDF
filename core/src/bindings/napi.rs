//! Native Node-API binding for RentnerPDF.
//!
//! The JavaScript thread owns the addon objects and all JavaScript handles.
//! Async jobs take owned input, assets, and the current font snapshot. The
//! engine's render pool sends owned results back through the completion queue.

// Unsafe code stays in the five modules that call Node-API. Their interfaces
// are safe, and the rest of the binding uses only those.
#[allow(unsafe_code)]
mod bytes;
#[forbid(unsafe_code)]
mod completion;
#[allow(unsafe_code)]
mod connection;
#[allow(unsafe_code)]
mod entry;
#[forbid(unsafe_code)]
mod exports;
#[forbid(unsafe_code)]
mod js;
#[forbid(unsafe_code)]
mod options;
#[forbid(unsafe_code)]
mod progress;
#[allow(unsafe_code)]
mod raw;
#[allow(unsafe_code)]
mod scope;

use std::borrow::Cow;
use std::cell::RefCell;
use std::ffi::CStr;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;

use crate::buffers::{Buffers, MIN_BYTES};
use crate::{
    CancelToken, Engine, EngineOptions, ErrorCode, FontSet, InputFormat, InvoiceFile,
    InvoiceSearch, Limits, PageExport, PageSelection, PdfEncryption, PdfMerge, ProgressSink,
    RenderInput, RenderOutput, invoice,
};

use completion::{Completions, Output, OutputKind};
use js::{ByteView, Env, Field, Result, Value};

type EngineResult<T> = std::result::Result<T, crate::Error>;

fn js_error<'js>(env: &Env<'js>, error: &crate::Error) -> Result<Value<'js>> {
    let object = env.error(&error.to_string())?;
    let details = error
        .details()
        .map(|(name, value)| env.string_key(name, value))
        .collect::<Result<Vec<_>>>()?;
    let details = if details.is_empty() {
        None
    } else {
        Some(Field::named(c"details", env.object_with(&details)?))
    };
    let fields = env.object_with_optional([
        Some(Field::named(c"code", env.string(error.code().as_str())?)),
        Some(Field::named(c"message", env.string(error.message())?)),
        optional_field(env, c"path", error.path())?,
        details,
    ])?;
    env.set(object, c"rentnerpdf", fields)?;
    Ok(object)
}

fn optional_field<'js>(
    env: &Env<'js>,
    name: &'static CStr,
    value: Option<&str>,
) -> Result<Option<Field<'js>>> {
    value
        .map(|value| env.string(value).map(|value| Field::named(name, value)))
        .transpose()
}

fn warnings<'js>(env: &Env<'js>, warnings: &[crate::Warning]) -> Result<Value<'js>> {
    env.array(warnings.iter(), |warning| {
        env.object_with_optional([
            Some(Field::named(c"code", env.string(warning.code().as_str())?)),
            Some(Field::named(c"message", env.string(warning.message())?)),
            optional_field(env, c"path", warning.path())?,
            optional_field(env, c"className", warning.class())?,
            optional_field(env, c"suggestion", warning.suggestion())?,
        ])
    })
}

fn render_result<'js>(env: &Env<'js>, output: &RenderOutput) -> Result<Value<'js>> {
    let pdf = env.buffer_copy(&output.pdf)?;
    let pages = u32::try_from(output.page_count).unwrap_or(u32::MAX);
    let warnings = warnings(env, &output.warnings)?;
    let diagnostics = env.array(output.diagnostics.iter(), |diagnostic| {
        let page = u32::try_from(diagnostic.page_index()).unwrap_or(u32::MAX);
        env.object_with(&[
            Field::named(c"pageIndex", env.number(f64::from(page))?),
            Field::named(c"path", env.string(diagnostic.path())?),
            Field::named(c"reason", env.string(diagnostic.reason().as_str())?),
            Field::named(c"message", env.string(diagnostic.message())?),
        ])
    })?;
    let image_diagnostics = env.array(output.image_diagnostics.iter(), |image| {
        let (dpi_x, dpi_y) = image.effective_dpi();
        env.object_with(&[
            Field::named(c"pageIndex", env.number(image.page_index as f64)?),
            Field::named(c"path", env.string(&image.path)?),
            Field::named(c"widthPx", env.number(f64::from(image.width_px))?),
            Field::named(c"heightPx", env.number(f64::from(image.height_px))?),
            Field::named(c"effectiveDpiX", env.number(dpi_x)?),
            Field::named(c"effectiveDpiY", env.number(dpi_y)?),
            Field::named(c"embeddedBytes", env.number(image.embedded_bytes as f64)?),
            Field::named(c"embedding", env.string(image.embedding.as_str())?),
        ])
    })?;
    env.object_with(&[
        Field::named(c"pdf", pdf),
        Field::named(c"pageCount", env.number(f64::from(pages))?),
        Field::named(c"warnings", warnings),
        Field::named(c"diagnostics", diagnostics),
        Field::named(c"imageDiagnostics", image_diagnostics),
    ])
}

/// `{ name, xml }` with the XML as a `Buffer`; `undefined` without a file.
fn invoice_result<'js>(env: &Env<'js>, file: Option<InvoiceFile>) -> Result<Value<'js>> {
    let Some(InvoiceFile { name, xml }) = file else {
        return env.undefined();
    };
    env.object_with(&[
        Field::named(c"name", env.string(&name)?),
        Field::named(c"xml", env.buffer_copy(&xml)?),
    ])
}

fn closed() -> crate::Error {
    crate::Error::new(
        ErrorCode::EngineClosed,
        "the engine is closed; create a new engine",
    )
}

fn guarded<T>(operation: impl FnOnce() -> EngineResult<T>) -> EngineResult<T> {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_owned());
        Err(crate::Error::new(
            ErrorCode::Internal,
            format!("the engine panicked: {message}"),
        ))
    })
}

#[derive(Clone, Copy)]
enum Format {
    Json,
    Markup(Option<crate::ir::DataChannel>),
}

impl Format {
    fn kind(self) -> InputFormat {
        match self {
            Self::Json => InputFormat::Json,
            Self::Markup(_) => InputFormat::Markup,
        }
    }

    fn input<'a>(
        self,
        input: RenderInput<'a>,
        assets: Vec<Vec<u8>>,
        cancel: Option<CancelToken>,
    ) -> RenderInput<'a> {
        let mut input = input.with_assets(assets);
        if let Self::Markup(Some(channel)) = self {
            input = input.with_channel(channel);
        }
        match cancel {
            Some(cancel) => input.with_cancel(cancel),
            None => input,
        }
    }

    fn channel(self) -> Option<crate::ir::DataChannel> {
        match self {
            Self::Json => None,
            Self::Markup(channel) => channel,
        }
    }
}

/// Inspect byte views after reading arguments that could run JavaScript.
/// Borrow their bytes only after all shared stores have been copied.
struct Input<'js> {
    data: ByteView<'js>,
    assets: Vec<ByteView<'js>>,
    format: Format,
}

struct Prepared<'a> {
    data: &'a [u8],
    assets: Vec<&'a [u8]>,
    format: Format,
}

impl<'js> Input<'js> {
    fn prepare<'a>(
        mut self,
        env: &'a mut Env<'js>,
        limits: &Limits,
    ) -> Result<EngineResult<Prepared<'a>>> {
        if let Err(error) =
            limits.check_input_sizes(self.data.len(), self.assets.iter().map(|asset| asset.len()))
        {
            return Ok(Err(error));
        }
        self.data = env.snapshot_shared(self.data)?;
        for asset in &mut self.assets {
            *asset = env.snapshot_shared(*asset)?;
        }
        let slices = env.bytes();
        let data = slices.view(self.data)?;
        let assets = self
            .assets
            .iter()
            .map(|&asset| slices.view(asset))
            .collect::<Result<Vec<_>>>()?;
        Ok(limits
            .check_input_sizes(data.len(), assets.iter().map(|asset| asset.len()))
            .map(|()| Prepared {
                data,
                assets,
                format: self.format,
            }))
    }
}

/// The small assets that a job keeps in one buffer.
const MAX_SHARED_BYTES: usize = 4 * 1024 * 1024;

/// A job's copies of its assets.
struct AssetCopies {
    /// The small assets one after another. Many separate copies would leave
    /// the allocator with free memory that it returns to the system.
    shared: Vec<u8>,
    assets: Vec<AssetCopy>,
}

enum AssetCopy {
    Shared(Range<usize>),
    /// A large asset, which the engine can keep without copying it again.
    Own(Vec<u8>),
}

impl AssetCopies {
    fn new(assets: &[&[u8]], buffers: &Buffers) -> Self {
        let mut total = 0;
        let own: Vec<bool> = assets
            .iter()
            .map(|asset| {
                let own = asset.len() >= MIN_BYTES || total + asset.len() > MAX_SHARED_BYTES;
                total += if own { 0 } else { asset.len() };
                own
            })
            .collect();
        let mut shared = buffers.take(total);
        let assets = assets
            .iter()
            .zip(own)
            .map(|(asset, own)| {
                if own {
                    let mut copy = buffers.take(asset.len());
                    copy.extend_from_slice(asset);
                    return AssetCopy::Own(copy);
                }
                let start = shared.len();
                shared.extend_from_slice(asset);
                AssetCopy::Shared(start..shared.len())
            })
            .collect();
        Self { shared, assets }
    }
}

struct Job {
    data: Vec<u8>,
    assets: AssetCopies,
    format: Format,
    cancel: Option<CancelToken>,
    fonts: FontSet,
}

impl Job {
    fn render(
        self,
        engine: &Engine,
        kind: OutputKind,
        progress: Option<ProgressSink>,
    ) -> EngineResult<Output> {
        let AssetCopies { shared, assets } = self.assets;
        let output = guarded(|| {
            let assets = assets.into_iter().map(|asset| match asset {
                AssetCopy::Shared(range) => Cow::Borrowed(&shared[range]),
                AssetCopy::Own(bytes) => Cow::Owned(bytes),
            });
            let mut input = self
                .format
                .input(
                    RenderInput::owned(self.data, self.format.kind()),
                    Vec::new(),
                    self.cancel,
                )
                .with_fonts(self.fonts);
            if let Some(progress) = progress {
                input = input.with_progress(progress);
            }
            match kind {
                OutputKind::Pdf => engine
                    .render_assets(input, assets.collect(), false)
                    .map(|output| Output::Pdf(output.pdf)),
                OutputKind::Detailed => engine
                    .render_assets(input, assets.collect(), true)
                    .map(Output::Detailed),
                #[cfg(feature = "live-preview")]
                OutputKind::Preview(request) => engine
                    .render_preview_detailed(
                        input.with_assets(assets.map(Cow::into_owned).collect()),
                        &request,
                    )
                    .map(Output::Detailed),
            }
        });
        engine.buffers().give(shared);
        output
    }
}

struct OpenEngine {
    engine: Arc<Engine>,
    completions: Completions,
}

/// A wrapped object may be reached again by an argument getter. Clone the
/// current state and never hold a RefCell borrow while calling Node-API.
struct NativeEngine(RefCell<Option<Rc<OpenEngine>>>);

impl NativeEngine {
    fn create<'js>(
        env: &mut Env<'js>,
        mut fonts: Vec<ByteView<'js>>,
        mut default_fonts: Vec<ByteView<'js>>,
        mut options: EngineOptions,
    ) -> Result<Self> {
        for (index, &font) in fonts.iter().chain(&default_fonts).enumerate() {
            options.limits.check_font_size(font.len(), index)?;
        }
        for font in fonts.iter_mut().chain(&mut default_fonts) {
            *font = env.snapshot_shared(*font)?;
        }
        let slices = env.bytes();
        let mut index = 0;
        let mut collect = |fonts: Vec<ByteView<'js>>| {
            fonts
                .into_iter()
                .map(|font| {
                    let font = slices.view(font)?;
                    options.limits.check_font_size(font.len(), index)?;
                    index += 1;
                    Ok(font.to_vec())
                })
                .collect::<Result<_>>()
        };
        options.fonts = collect(fonts)?;
        options.default_fonts = collect(default_fonts)?;
        let engine = guarded(|| Engine::new(options))?;
        Ok(Self(RefCell::new(Some(Rc::new(OpenEngine {
            completions: Completions::new(env, Arc::clone(engine.buffers()))?,
            engine: Arc::new(engine),
        })))))
    }

    fn close(&self) {
        let open = self.0.borrow_mut().take();
        if let Some(open) = open {
            // The completions hold the store until the host finalizes them.
            open.engine.buffers().close();
        }
    }

    fn closed(&self) -> bool {
        self.0.borrow().is_none()
    }

    fn open(&self) -> EngineResult<Rc<OpenEngine>> {
        self.0.borrow().as_ref().map(Rc::clone).ok_or_else(closed)
    }

    fn register_font<'js>(&self, env: &mut Env<'js>, font: Value<'js>) -> Result<()> {
        let initial = self.open()?;
        let font = env.inspect_bytes(font)?;
        initial
            .engine
            .limits()
            .check_font_size(font.len(), initial.engine.fonts().faces().len())?;
        let font = env.snapshot_shared(font)?;
        let open = self.open()?;
        let bytes = env.bytes().view(font)?;
        guarded(|| open.engine.register_font(bytes.to_vec()))?;
        Ok(())
    }

    fn render_sync<'js>(
        &self,
        env: &mut Env<'js>,
        input: Input<'js>,
        detailed: bool,
    ) -> Result<Value<'js>> {
        let initial = self.open()?;
        let input = input.prepare(env, initial.engine.limits())??;
        let open = self.open()?;
        let output = guarded(|| {
            open.engine.render_borrowed_assets(
                input.data,
                input.format.kind(),
                input.format.channel(),
                &input.assets,
                detailed,
            )
        })?;
        let result = if detailed {
            render_result(env, &output)
        } else {
            env.buffer_copy(&output.pdf)
        };
        open.engine.buffers().give(output.pdf);
        result
    }

    fn render_async<'js>(
        &self,
        env: &mut Env<'js>,
        input: Input<'js>,
        cancel: Option<CancelToken>,
        progress: Option<Value<'js>>,
        kind: OutputKind,
    ) -> Result<Value<'js>> {
        let initial = self.open()?;
        let job = match cancel.as_ref().map(CancelToken::check).transpose() {
            Err(error) => Err(error),
            Ok(_) => input
                .prepare(env, initial.engine.limits())?
                .map(|input| Job {
                    data: input.data.to_vec(),
                    assets: AssetCopies::new(&input.assets, initial.engine.buffers()),
                    format: input.format,
                    cancel,
                    fonts: initial.engine.fonts(),
                }),
        };
        self.spawn(env, progress, move |engine, progress| {
            job?.render(engine, kind, progress)
        })
    }

    /// Exports pages on the render threads, like a render.
    fn export_pages<'js>(
        &self,
        env: &mut Env<'js>,
        source: ByteView<'js>,
        pages: Vec<PageSelection>,
        cancel: Option<CancelToken>,
    ) -> Result<Value<'js>> {
        let initial = self.open()?;
        let cancel = cancel.unwrap_or_default();
        let checked = cancel
            .check()
            .and_then(|()| crate::page_export::check_size(source.len(), initial.engine.limits()));
        let export = match checked {
            Err(error) => Err(error),
            Ok(()) => {
                let source = env.snapshot_shared(source)?;
                let source = env.bytes().view(source)?.to_vec();
                Ok(PageExport::new(source, pages).with_cancel(cancel))
            }
        };
        self.spawn(env, None, move |engine, _| {
            let export = export?;
            guarded(|| engine.export_pages(export).map(Output::Pdf))
        })
    }

    /// Merges documents on the render threads. `parts` are the numbers of
    /// [`PdfMerge::from_numbers`].
    fn merge_pdfs<'js>(
        &self,
        env: &mut Env<'js>,
        sources: Vec<ByteView<'js>>,
        parts: &[u32],
        cancel: Option<CancelToken>,
    ) -> Result<Value<'js>> {
        let initial = self.open()?;
        let cancel = cancel.unwrap_or_default();
        let size = sources.iter().map(|source| source.len()).sum();
        let checked = cancel
            .check()
            .and_then(|()| crate::page_export::check_size(size, initial.engine.limits()));
        let merge = match checked {
            Err(error) => Err(error),
            Ok(()) => {
                let mut copies = Vec::with_capacity(sources.len());
                for source in sources {
                    let source = env.snapshot_shared(source)?;
                    copies.push(env.bytes().view(source)?.to_vec());
                }
                PdfMerge::from_numbers(copies, parts).map(|merge| merge.with_cancel(cancel))
            }
        };
        self.spawn(env, None, move |engine, _| {
            let merge = merge?;
            guarded(|| engine.merge_pdfs(merge).map(Output::Pdf))
        })
    }

    /// Protects a PDF on the render threads. `protect` adds the passwords.
    fn encrypt_pdf<'js>(
        &self,
        env: &mut Env<'js>,
        source: ByteView<'js>,
        protect: impl FnOnce(Vec<u8>) -> PdfEncryption,
        cancel: Option<CancelToken>,
    ) -> Result<Value<'js>> {
        self.open()?;
        let cancel = cancel.unwrap_or_default();
        let encryption = match cancel.check() {
            Err(error) => Err(error),
            Ok(()) => {
                let source = env.snapshot_shared(source)?;
                let source = env.bytes().view(source)?.to_vec();
                Ok(protect(source).with_cancel(cancel))
            }
        };
        self.spawn(env, None, move |engine, _| {
            let encryption = encryption?;
            guarded(|| engine.encrypt_pdf(encryption).map(Output::Pdf))
        })
    }

    /// Protects a PDF on the JavaScript thread.
    fn encrypt_pdf_sync<'js>(
        &self,
        env: &mut Env<'js>,
        source: ByteView<'js>,
        protect: impl FnOnce(Vec<u8>) -> PdfEncryption,
    ) -> Result<Value<'js>> {
        let open = self.open()?;
        let source = env.snapshot_shared(source)?;
        let source = env.bytes().view(source)?.to_vec();
        let pdf = guarded(|| open.engine.encrypt_pdf(protect(source)))?;
        env.buffer_copy(&pdf)
    }

    /// Searches a PDF for its invoice on the render threads, like an export.
    fn invoice_file<'js>(
        &self,
        env: &mut Env<'js>,
        source: ByteView<'js>,
        cancel: Option<CancelToken>,
    ) -> Result<Value<'js>> {
        let initial = self.open()?;
        let cancel = cancel.unwrap_or_default();
        let checked = cancel
            .check()
            .and_then(|()| crate::page_export::check_size(source.len(), initial.engine.limits()));
        let search = match checked {
            Err(error) => Err(error),
            Ok(()) => {
                let source = env.snapshot_shared(source)?;
                let source = env.bytes().view(source)?.to_vec();
                Ok(InvoiceSearch::new(source).with_cancel(cancel))
            }
        };
        self.spawn(env, None, move |engine, _| {
            let search = search?;
            guarded(|| engine.invoice_file(search).map(Output::Invoice))
        })
    }

    /// Validates the XML of an invoice off the JavaScript thread, without
    /// waiting for the queued renders; the promise settles with the JSON of
    /// `validateXmlInvoice()`.
    fn validate_xml_invoice<'js>(
        &self,
        env: &mut Env<'js>,
        xml: String,
        limits: invoice::Limits,
        cancel: Option<CancelToken>,
    ) -> Result<Value<'js>> {
        let cancel = cancel.unwrap_or_default();
        let open = self.open()?;
        let (ticket, promise) = open.completions.register(env, None)?;
        open.engine.spawn_check(move |engine| {
            // Too short to stop halfway, but it need not start.
            let validation = cancel.check().and_then(|()| {
                let _active = engine.begin();
                guarded(|| {
                    let validation = invoice::validate(invoice::Source::Text(&xml), &limits);
                    Ok(Output::Json(validation.to_json()))
                })
            });
            ticket.complete(validation);
        });
        Ok(promise)
    }

    /// Runs `job` on a render thread; the promise settles with its result.
    /// The job gets a sink that reports to `progress`, if there is one.
    fn spawn<'js>(
        &self,
        env: &mut Env<'js>,
        progress: Option<Value<'js>>,
        job: impl FnOnce(&Engine, Option<ProgressSink>) -> EngineResult<Output> + Send + 'static,
    ) -> Result<Value<'js>> {
        let open = self.open()?;
        let (ticket, promise) = open.completions.register(env, progress)?;
        let sink = ticket.progress_sink();
        open.engine
            .spawn(move |engine| ticket.complete(job(engine, sink)));
        Ok(promise)
    }
}

#[cfg(test)]
mod tests;
