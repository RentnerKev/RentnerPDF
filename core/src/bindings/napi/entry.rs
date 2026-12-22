//! The two symbols that a Node-API host looks up in the addon.

use std::ptr;

use super::scope::{Value, scoped};
use super::{exports, raw};

// SAFETY: No other symbol of the addon has this name, which Node-API reserves
// for a function of this type.
#[unsafe(no_mangle)]
extern "C" fn node_api_module_get_api_version_v1() -> i32 {
    // Type tags are available from Node-API version 8.
    8
}

// SAFETY: As above.
#[unsafe(no_mangle)]
unsafe extern "C" fn napi_register_module_v1(env: raw::Env, exports: raw::Value) -> raw::Value {
    // SAFETY: Node supplies both handles for this call.
    unsafe {
        if let Err(error) = raw::load() {
            raw::throw_load_error(env, error);
            return ptr::null_mut();
        }
        scoped(env, |env| exports::module(env, Value::from_raw(exports)))
    }
}
