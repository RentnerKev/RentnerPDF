//! ABI exports and the only imports. The host may write exactly the requested
//! byte ranges during synchronous calls. It must not retain pointers after
//! the request is consumed, the import returns, or the result is released.

use std::cell::RefCell;

use crate::{Error, ErrorCode, RenderProgress};

use super::Runtime;
use super::wire::{allocation_failed, invalid};

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_abi_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_ir_version() -> u32 {
    crate::ir::IR_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_default_max_font_bytes() -> u32 {
    u32::try_from(crate::Limits::default().max_font_bytes).unwrap_or(u32::MAX)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_request(len: u32) -> u32 {
    RUNTIME.with(|runtime| {
        runtime
            .try_borrow_mut()
            .ok()
            .and_then(|mut runtime| runtime.request(len).map(|bytes| bytes.as_mut_ptr() as u32))
            .unwrap_or(0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_call(op: u32, engine: u32) -> u32 {
    RUNTIME.with(|runtime| {
        // Keep the borrow during imports, so reentrant calls cannot drop or
        // change an engine or invalidate memory currently owned by this call.
        runtime
            .try_borrow_mut()
            .map_or(2, |mut runtime| runtime.call(op, engine))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_result_ptr(part: u32) -> u32 {
    RUNTIME.with(|runtime| {
        let Ok(runtime) = runtime.try_borrow() else {
            return 0;
        };
        let bytes = runtime.result.part(part);
        if bytes.is_empty() {
            0
        } else {
            bytes.as_ptr() as u32
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_result_len(part: u32) -> u32 {
    RUNTIME.with(|runtime| {
        runtime
            .try_borrow()
            .map_or(0, |runtime| runtime.result.part(part).len() as u32)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_release() {
    RUNTIME.with(|runtime| {
        if let Ok(mut runtime) = runtime.try_borrow_mut() {
            runtime.release();
        }
    });
}

/// The scripts whose dictionaries the last call needed in vain, one bit per
/// slot, and forgets them. The host supplies them with operation 17 and calls
/// again.
#[cfg(any(test, not(feature = "line-break-dictionaries")))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_take_missing_dictionaries() -> u32 {
    crate::text::dictionaries::take_missing()
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_engine_drop(handle: u32) {
    RUNTIME.with(|runtime| {
        if let Ok(mut runtime) = runtime.try_borrow_mut() {
            runtime.drop_engine(handle);
        }
    });
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "rentnerpdf")]
// SAFETY: The facade supplies these imports with these types, and
// WebAssembly checks the types when it instantiates the module. The safe
// ones take and return plain numbers, so any host function is sound: the
// callers check what they return.
unsafe extern "C" {
    #[link_name = "length"]
    safe fn host_length(index: u32) -> f64;
    /// Writes `len` bytes to `ptr`, which must be writable.
    #[link_name = "copy"]
    fn host_copy(index: u32, ptr: u32, len: u32) -> u32;
    #[link_name = "progress"]
    safe fn host_progress(stage: u32, page: f64, pages: f64, fraction: f64);
}

/// Reports a render's progress to the host while the render runs: the
/// stage's number, the page and the page count (-1 when unknown) and the
/// fraction. Older hosts' renders pass no callback, and the host ignores
/// reports without one.
pub(super) fn report_progress(progress: &RenderProgress) {
    let count = |value: Option<usize>| value.map_or(-1.0, |value| value as f64);
    let (page, pages) = (count(progress.page), count(progress.pages));
    #[cfg(target_arch = "wasm32")]
    host_progress(progress.stage.index(), page, pages, progress.fraction);
    #[cfg(not(target_arch = "wasm32"))]
    super::tests::host_progress(progress.stage.index(), page, pages, progress.fraction);
}

pub(super) fn buffer_length(index: u32) -> Result<u32, Error> {
    #[cfg(target_arch = "wasm32")]
    let len = host_length(index);
    // Only tests compile this module for other targets.
    #[cfg(not(target_arch = "wasm32"))]
    let len = super::tests::host_length(index);

    if len == -1.0 {
        return Err(buffer_unavailable());
    }
    if len.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&len) {
        return Err(invalid(
            "a buffer length is outside the WebAssembly address range",
        ));
    }
    Ok(len as u32)
}

pub(super) fn read_buffer(index: u32, len: u32) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::<u8>::new();
    bytes
        .try_reserve_exact((len as usize).max(1))
        .map_err(|_| allocation_failed())?;
    #[cfg(target_arch = "wasm32")]
    {
        let spare = bytes.spare_capacity_mut();
        // SAFETY: this allocation has room for len bytes. The synchronous
        // facade checks the actual view length and copies exactly len bytes
        // into this range before returning 0. No borrow of initialized bytes
        // exists during the copy, and a failed copy leaves the length zero.
        unsafe {
            if host_copy(index, spare.as_mut_ptr() as u32, len) == 0 {
                bytes.set_len(len as usize);
                return Ok(bytes);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if super::tests::host_copy(index, &mut bytes, len) {
        return Ok(bytes);
    }

    Err(buffer_unavailable())
}

fn buffer_unavailable() -> Error {
    Error::new(
        ErrorCode::Internal,
        "cannot read a WebAssembly input buffer",
    )
}
