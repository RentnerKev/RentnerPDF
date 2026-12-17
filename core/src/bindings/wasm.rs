//! The synchronous WebAssembly ABI for the RentnerPDF engine.
//!
//! The host writes metadata into a Rust-owned request and calls an operation
//! on an engine handle. Rust checks buffer lengths and channel indices before
//! asking the host to copy each document, asset, or font. Results stay owned
//! by Rust until the host has copied them and released the call.

#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod abi;
mod operations;
mod wire;

use crate::{Engine, Error, ErrorCode};

use wire::{ResultParts, Writer, allocation_failed, invalid};

// Keep small wire buffers warm without retaining a large theme or report.
const WIRE_CACHE_BYTES: usize = 64 * 1024;

#[derive(Default)]
struct Runtime {
    request: Vec<u8>,
    result: ResultParts,
    engines: Vec<(u32, Engine)>,
    last_handle: u32,
}

impl Runtime {
    fn request(&mut self, len: u32) -> Option<&mut [u8]> {
        self.release();
        // Allocate even for an empty request, so zero always means failure.
        self.request.try_reserve_exact((len as usize).max(1)).ok()?;
        self.request.resize(len as usize, 0);
        Some(&mut self.request)
    }

    fn call(&mut self, op: u32, engine: u32) -> u32 {
        let mut result = std::mem::take(&mut self.result);
        result.clear();
        let mut request = std::mem::take(&mut self.request);
        let status = match self.dispatch(op, engine, &request, &mut result) {
            Ok(()) => 0,
            Err(error) => match result.error(&error) {
                Ok(()) => 1,
                Err(_) => {
                    result.clear();
                    2
                }
            },
        };
        request.clear();
        if request.capacity() <= WIRE_CACHE_BYTES {
            self.request = request;
        }
        self.result = result;
        status
    }

    fn release(&mut self) {
        self.request.clear();
        if self.request.capacity() > WIRE_CACHE_BYTES {
            self.request = Vec::new();
        }
        self.result.clear();
    }

    fn add_engine(&mut self, engine: Engine, metadata: &mut Writer) -> Result<(), Error> {
        let handle = self.last_handle.checked_add(1).ok_or_else(|| {
            Error::new(ErrorCode::Internal, "the engine handle space is exhausted")
        })?;
        let limits = engine.limits();
        metadata.u32(handle)?;
        for limit in [
            limits.max_input_bytes,
            limits.max_asset_bytes,
            limits.max_font_bytes,
        ] {
            metadata.u32(u32::try_from(limit).unwrap_or(u32::MAX))?;
        }
        self.engines
            .try_reserve(1)
            .map_err(|_| allocation_failed())?;
        self.engines.push((handle, engine));
        self.last_handle = handle;
        Ok(())
    }

    fn engine(&self, handle: u32) -> Result<&Engine, Error> {
        self.engines
            .iter()
            .find_map(|(id, engine)| (*id == handle).then_some(engine))
            .ok_or_else(|| Error::new(ErrorCode::EngineClosed, "the engine is closed"))
    }

    fn drop_engine(&mut self, handle: u32) {
        if let Some(index) = self.engines.iter().position(|(id, _)| *id == handle) {
            self.engines.swap_remove(index);
        }
    }

    fn dispatch(
        &mut self,
        op: u32,
        handle: u32,
        request: &[u8],
        result: &mut ResultParts,
    ) -> Result<(), Error> {
        match op {
            1 => operations::version(request, &mut result.metadata),
            2 => self.add_engine(operations::create_engine(request)?, &mut result.metadata),
            3 => operations::register_font(self.engine(handle)?, request),
            4 => operations::render(
                self.engine(handle)?,
                request,
                crate::InputFormat::Json,
                false,
                result,
            ),
            5 => operations::render(
                self.engine(handle)?,
                request,
                crate::InputFormat::Json,
                true,
                result,
            ),
            6 => operations::render(
                self.engine(handle)?,
                request,
                crate::InputFormat::Markup,
                false,
                result,
            ),
            7 => operations::render(
                self.engine(handle)?,
                request,
                crate::InputFormat::Markup,
                true,
                result,
            ),
            8 => operations::debug_paths(request, &mut result.metadata),
            9 => operations::stats(self.engine(handle)?, request, &mut result.metadata),
            10 => operations::theme_warnings(self.engine(handle)?, request, &mut result.metadata),
            #[cfg(feature = "live-preview")]
            11 => operations::render_preview(
                self.engine(handle)?,
                request,
                crate::InputFormat::Json,
                result,
            ),
            #[cfg(feature = "live-preview")]
            12 => operations::render_preview(
                self.engine(handle)?,
                request,
                crate::InputFormat::Markup,
                result,
            ),
            13 => operations::export_pages(self.engine(handle)?, request, result),
            14 => operations::merge_pdfs(self.engine(handle)?, request, result),
            _ => Err(invalid("unknown WebAssembly operation")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Runtime;

    #[test]
    fn requests_are_zeroed_and_consumed_and_replace_previous_results() {
        let mut runtime = Runtime::default();
        let request = runtime.request(1);
        assert!(request.is_some_and(|request| request == [0]));
        assert_eq!(runtime.call(1, 0), 1);
        assert!(runtime.request.is_empty());
        assert!(!runtime.result.part(0).is_empty());
        assert!(runtime.result.part(1).is_empty());

        assert!(runtime.request(0).is_some());
        assert!(runtime.result.part(0).is_empty());
        assert_eq!(runtime.call(1, 0), 0);
        assert!(!runtime.result.part(0).is_empty());
        runtime.release();
        assert!(runtime.result.part(0).is_empty());
    }
}
