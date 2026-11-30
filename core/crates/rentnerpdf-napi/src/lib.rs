//! Node-API binding for the RentnerPDF engine (Node.js, Bun, Deno).
//!
//! Errors carry the engine's stable code as message prefix
//! (`INVALID_DOCUMENT: …`); the TypeScript layer turns it into
//! `RentnerPdfError.code`.

use std::sync::Arc;

use napi::bindgen_prelude::{AsyncTask, Buffer, Uint8Array};
use napi::{Env, Error, Result, Status, Task};
use napi_derive::napi;

fn to_napi(error: &rentnerpdf::Error) -> Error {
    Error::new(Status::GenericFailure, error.to_string())
}

/// Returns the version of the native RentnerPDF engine.
#[napi]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}

/// A native engine with its registered fonts; safe to share between renders.
#[napi]
pub struct NativeEngine {
    inner: Arc<rentnerpdf::Engine>,
}

#[napi]
impl NativeEngine {
    /// Creates an engine. The first font's family is the default family;
    /// `defaultFonts` (the bundled Noto Sans family) serve the families
    /// `fonts` does not define.
    #[napi(constructor)]
    pub fn new(fonts: Vec<Uint8Array>, default_fonts: Option<Vec<Uint8Array>>) -> Result<Self> {
        let copy = |fonts: &[Uint8Array]| fonts.iter().map(|font| font.to_vec()).collect();
        let options = rentnerpdf::EngineOptions {
            fonts: copy(&fonts),
            default_fonts: default_fonts.as_deref().map(copy).unwrap_or_default(),
            ..rentnerpdf::EngineOptions::default()
        };
        rentnerpdf::Engine::new(options)
            .map(|engine| Self {
                inner: Arc::new(engine),
            })
            .map_err(|error| to_napi(&error))
    }

    /// Renders UTF-8 IR JSON on the calling thread.
    #[napi]
    pub fn render_sync(&self, input: Uint8Array) -> Result<Buffer> {
        self.inner
            .render(&input)
            .map(Buffer::from)
            .map_err(|error| to_napi(&error))
    }

    /// Renders UTF-8 IR JSON on the libuv thread pool. The input is copied,
    /// because borrowed JavaScript memory is only valid during the call.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn render(&self, input: Uint8Array) -> AsyncTask<RenderTask> {
        AsyncTask::new(RenderTask {
            engine: Arc::clone(&self.inner),
            input: input.to_vec(),
        })
    }
}

pub struct RenderTask {
    engine: Arc<rentnerpdf::Engine>,
    input: Vec<u8>,
}

impl Task for RenderTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        self.engine
            .render(&self.input)
            .map_err(|error| to_napi(&error))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.into())
    }
}
