//! Platform adapters for the engine. Each distributed library exports one ABI.

#[cfg(all(not(target_arch = "wasm32"), any(test, rentnerpdf_napi)))]
mod napi;

#[cfg(any(test, all(target_arch = "wasm32", rentnerpdf_wasm)))]
mod wasm;
