//! Primitives exchanged with the TypeScript adapter through wasm-bindgen.

use rentnerpdf::{Error, ErrorCode, RenderOutput, Warning};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;

pub(crate) type JsResult<T> = Result<T, JsValue>;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "WasmBufferSource")]
    pub type BufferSource;

    // The glue copies the returned view into an owned Rust buffer. The
    // adapter provides each view only after the caller has checked its size.
    #[wasm_bindgen(method, structural, catch)]
    pub fn read(this: &BufferSource, index: usize) -> Result<Vec<u8>, JsValue>;

    #[wasm_bindgen(typescript_type = "WasmRenderReport")]
    pub type Report;

    #[wasm_bindgen(method, structural, catch)]
    fn pages(this: &Report, count: u32) -> Result<(), JsValue>;

    #[wasm_bindgen(method, structural, catch)]
    fn warning(
        this: &Report,
        code: &str,
        message: &str,
        path: Option<&str>,
        class_name: Option<&str>,
        suggestion: Option<&str>,
    ) -> Result<(), JsValue>;

    #[wasm_bindgen(method, structural, catch)]
    fn diagnostic(
        this: &Report,
        page_index: u32,
        path: &str,
        reason: &str,
        message: &str,
    ) -> Result<(), JsValue>;
}

#[wasm_bindgen(typescript_custom_section)]
const VALUE_TYPES: &str = r#"
/** Supplies one fixed byte view at a time, in the order requested by the engine. */
export interface WasmBufferSource {
    read(index: number): Uint8Array;
}

/** Collects detailed rendering values and theme warnings in TypeScript. */
export interface WasmRenderReport {
    pages(count: number): void;
    warning(code: string, message: string, path: string | undefined, className: string | undefined, suggestion: string | undefined): void;
    diagnostic(pageIndex: number, path: string, reason: string, message: string): void;
}
"#;

/// An owned engine error consumed by the TypeScript adapter.
#[wasm_bindgen]
pub struct EngineFailure(Error);

#[wasm_bindgen]
impl EngineFailure {
    #[wasm_bindgen(getter)]
    pub fn code(&self) -> String {
        self.0.code().as_str().to_owned()
    }

    #[wasm_bindgen(getter)]
    pub fn message(&self) -> String {
        self.0.message().to_owned()
    }

    #[wasm_bindgen(getter)]
    pub fn path(&self) -> Option<String> {
        self.0.path().map(str::to_owned)
    }

    #[wasm_bindgen(getter)]
    pub fn display(&self) -> String {
        self.0.to_string()
    }

    /// Alternating detail names and values.
    pub fn details(&self) -> Vec<String> {
        self.0
            .details()
            .flat_map(|(name, value)| [name.to_owned(), value.to_owned()])
            .collect()
    }
}

pub(crate) fn to_js(error: Error) -> JsValue {
    EngineFailure(error).into()
}

pub(crate) fn invalid(message: impl Into<String>) -> JsValue {
    to_js(Error::new(ErrorCode::InvalidDocument, message))
}

pub(crate) fn read_sized(source: &BufferSource, index: usize, length: u32) -> JsResult<Vec<u8>> {
    let bytes = source.read(index)?;
    if bytes.len() != length as usize {
        return Err(invalid("a render buffer changed size after validation"));
    }
    Ok(bytes)
}

pub(crate) fn report_warnings(report: &Report, warnings: &[Warning]) -> JsResult<()> {
    for warning in warnings {
        report.warning(
            warning.code().as_str(),
            warning.message(),
            warning.path(),
            warning.class(),
            warning.suggestion(),
        )?;
    }
    Ok(())
}

pub(crate) fn report_output(report: &Report, output: RenderOutput) -> JsResult<Vec<u8>> {
    report.pages(u32::try_from(output.page_count).unwrap_or(u32::MAX))?;
    report_warnings(report, &output.warnings)?;
    for diagnostic in &output.diagnostics {
        let page_index = u32::try_from(diagnostic.page_index()).unwrap_or(u32::MAX);
        report.diagnostic(
            page_index,
            diagnostic.path(),
            diagnostic.reason().as_str(),
            diagnostic.message(),
        )?;
    }
    Ok(output.pdf)
}
