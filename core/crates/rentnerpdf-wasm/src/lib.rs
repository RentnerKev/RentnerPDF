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

use std::collections::HashMap;

use rentnerpdf::{Engine, Error, ErrorCode};

use wire::{ResultParts, allocation_failed, invalid};

#[derive(Default)]
struct Runtime {
    request: Option<Vec<u8>>,
    result: ResultParts,
    engines: HashMap<u32, Engine>,
    last_handle: u32,
}

impl Runtime {
    fn request(&mut self, len: u32) -> Option<&mut [u8]> {
        self.release();
        let mut bytes = Vec::new();
        // Allocate even for an empty request, so zero always means failure.
        bytes.try_reserve_exact((len as usize).max(1)).ok()?;
        bytes.resize(len as usize, 0);
        Some(self.request.insert(bytes))
    }

    fn call(&mut self, op: u32, engine: u32) -> u32 {
        self.result = ResultParts::default();
        let request = self.request.take().unwrap_or_default();
        match self.dispatch(op, engine, &request) {
            Ok(result) => {
                self.result = result;
                0
            }
            Err(error) => {
                let Ok(result) = ResultParts::error(&error) else {
                    return 2;
                };
                self.result = result;
                1
            }
        }
    }

    fn release(&mut self) {
        self.request = None;
        self.result = ResultParts::default();
    }

    fn add_engine(&mut self, engine: Engine) -> Result<ResultParts, Error> {
        let handle = self.last_handle.checked_add(1).ok_or_else(|| {
            Error::new(ErrorCode::Internal, "the engine handle space is exhausted")
        })?;
        let limits = engine.limits();
        let mut result = ResultParts::default();
        result.metadata.u32(handle)?;
        for limit in [
            limits.max_input_bytes,
            limits.max_asset_bytes,
            limits.max_font_bytes,
        ] {
            result
                .metadata
                .u32(u32::try_from(limit).unwrap_or(u32::MAX))?;
        }
        self.engines
            .try_reserve(1)
            .map_err(|_| allocation_failed())?;
        self.engines.insert(handle, engine);
        self.last_handle = handle;
        Ok(result)
    }

    fn engine(&self, handle: u32) -> Result<&Engine, Error> {
        self.engines
            .get(&handle)
            .ok_or_else(|| Error::new(ErrorCode::EngineClosed, "the engine is closed"))
    }

    fn dispatch(&mut self, op: u32, handle: u32, request: &[u8]) -> Result<ResultParts, Error> {
        match op {
            1 => operations::version(request),
            2 => self.add_engine(operations::create_engine(request)?),
            3 => operations::register_font(self.engine(handle)?, request),
            4 => operations::render(
                self.engine(handle)?,
                request,
                rentnerpdf::InputFormat::Json,
                false,
            ),
            5 => operations::render(
                self.engine(handle)?,
                request,
                rentnerpdf::InputFormat::Json,
                true,
            ),
            6 => operations::render(
                self.engine(handle)?,
                request,
                rentnerpdf::InputFormat::Markup,
                false,
            ),
            7 => operations::render(
                self.engine(handle)?,
                request,
                rentnerpdf::InputFormat::Markup,
                true,
            ),
            8 => operations::debug_paths(request),
            9 => operations::stats(self.engine(handle)?, request),
            10 => operations::theme_warnings(self.engine(handle)?, request),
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
        assert!(runtime.request.is_none());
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
