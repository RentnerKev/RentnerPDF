//! The Node-API ABI used by this addon, from Node's `js_native_api.h` and
//! `node_api.h` and their companion type headers. The host supplies the
//! functions at registration.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::OnceLock;

macro_rules! opaque_handle {
    ($handle:ident, $opaque:ident) => {
        #[repr(C)]
        pub(super) struct $opaque {
            _private: [u8; 0],
        }

        pub(super) type $handle = *mut $opaque;
    };
}

opaque_handle!(Env, OpaqueEnv);
opaque_handle!(Value, OpaqueValue);
opaque_handle!(CallbackInfo, OpaqueCallbackInfo);
opaque_handle!(Ref, OpaqueRef);
opaque_handle!(Deferred, OpaqueDeferred);
opaque_handle!(ThreadsafeFunction, OpaqueThreadsafeFunction);

pub(super) type Callback = unsafe extern "C" fn(Env, CallbackInfo) -> Value;
pub(super) type Finalize = unsafe extern "C" fn(Env, *mut c_void, *mut c_void);
pub(super) type CallJs = unsafe extern "C" fn(Env, Value, *mut c_void, *mut c_void);
pub(super) type CleanupHook = unsafe extern "C" fn(*mut c_void);

pub(super) type Status = c_int;
pub(super) const OK: Status = 0;
pub(super) const PENDING_EXCEPTION: Status = 10;
pub(super) const CLOSING: Status = 16;

pub(super) type ValueType = c_int;
pub(super) const UNDEFINED: ValueType = 0;
pub(super) const NULL: ValueType = 1;
pub(super) const FUNCTION: ValueType = 7;

pub(super) type TypedarrayType = c_int;
pub(super) const UINT8_ARRAY: TypedarrayType = 1;

pub(super) type PropertyAttributes = c_int;
const WRITABLE: PropertyAttributes = 1 << 0;
pub(super) const ENUMERABLE: PropertyAttributes = 1 << 1;
pub(super) const CONFIGURABLE: PropertyAttributes = 1 << 2;
pub(super) const DEFAULT_JSPROPERTY: PropertyAttributes = WRITABLE | ENUMERABLE | CONFIGURABLE;

pub(super) type TsfnReleaseMode = c_int;
pub(super) const TSFN_RELEASE: TsfnReleaseMode = 0;
pub(super) const TSFN_ABORT: TsfnReleaseMode = 1;

pub(super) type TsfnCallMode = c_int;
pub(super) const TSFN_NONBLOCKING: TsfnCallMode = 0;

#[repr(C)]
pub(super) struct PropertyDescriptor {
    pub(super) utf8name: *const c_char,
    pub(super) name: Value,
    pub(super) method: Option<Callback>,
    pub(super) getter: Option<Callback>,
    pub(super) setter: Option<Callback>,
    pub(super) value: Value,
    pub(super) attributes: PropertyAttributes,
    pub(super) data: *mut c_void,
}

#[repr(C)]
pub(super) struct TypeTag {
    pub(super) lower: u64,
    pub(super) upper: u64,
}

macro_rules! node_api {
    ($(fn $symbol:ident($($arg:ident: $arg_type:ty),* $(,)?);)*) => {
        pub(super) struct Api {
            $(pub(super) $symbol: unsafe extern "C" fn($($arg: $arg_type),*) -> Status,)*
        }

        impl Api {
            fn from_host(host: &Host) -> Result<Self, LoadError> {
                Ok(Self {
                    $($symbol: {
                        // SAFETY: Rust identifiers contain no NUL bytes.
                        const NAME: &CStr = unsafe {
                            CStr::from_bytes_with_nul_unchecked(
                                concat!(stringify!($symbol), "\0").as_bytes(),
                            )
                        };
                        let address = host.symbol(NAME).ok_or(LoadError::MissingSymbol(NAME))?;
                        // SAFETY: The host's Node-API export has this matching C ABI.
                        unsafe {
                            std::mem::transmute::<
                                *mut c_void,
                                unsafe extern "C" fn($($arg_type),*) -> Status,
                            >(address.as_ptr())
                        }
                    },)*
                })
            }
        }
    };
}

node_api! {
    fn napi_get_undefined(env: Env, result: *mut Value);
    fn napi_get_global(env: Env, result: *mut Value);
    fn napi_get_boolean(env: Env, value: bool, result: *mut Value);
    fn napi_create_object(env: Env, result: *mut Value);
    fn napi_create_array_with_length(env: Env, length: usize, result: *mut Value);
    fn napi_create_double(env: Env, value: f64, result: *mut Value);
    fn napi_create_string_utf8(env: Env, bytes: *const c_char, length: usize, result: *mut Value);
    fn napi_create_function(
        env: Env,
        utf8name: *const c_char,
        length: usize,
        callback: Option<Callback>,
        data: *mut c_void,
        result: *mut Value,
    );
    fn napi_create_error(env: Env, code: Value, message: Value, result: *mut Value);
    fn napi_typeof(env: Env, value: Value, result: *mut ValueType);
    fn napi_get_value_double(env: Env, value: Value, result: *mut f64);
    fn napi_get_value_bool(env: Env, value: Value, result: *mut bool);
    fn napi_get_value_string_utf8(
        env: Env,
        value: Value,
        buffer: *mut c_char,
        size: usize,
        result: *mut usize,
    );
    fn napi_get_named_property(env: Env, object: Value, name: *const c_char, result: *mut Value);
    fn napi_get_element(env: Env, object: Value, index: u32, result: *mut Value);
    fn napi_set_element(env: Env, object: Value, index: u32, value: Value);
    fn napi_define_properties(
        env: Env,
        object: Value,
        property_count: usize,
        properties: *const PropertyDescriptor,
    );
    fn napi_is_array(env: Env, value: Value, result: *mut bool);
    fn napi_get_array_length(env: Env, value: Value, result: *mut u32);
    fn napi_new_instance(
        env: Env,
        constructor: Value,
        argc: usize,
        argv: *const Value,
        result: *mut Value,
    );
    fn napi_get_cb_info(
        env: Env,
        info: CallbackInfo,
        argc: *mut usize,
        argv: *mut Value,
        this_arg: *mut Value,
        data: *mut *mut c_void,
    );
    fn napi_get_new_target(env: Env, info: CallbackInfo, result: *mut Value);
    fn napi_define_class(
        env: Env,
        utf8name: *const c_char,
        length: usize,
        constructor: Option<Callback>,
        data: *mut c_void,
        property_count: usize,
        properties: *const PropertyDescriptor,
        result: *mut Value,
    );
    fn napi_wrap(
        env: Env,
        object: Value,
        native: *mut c_void,
        finalize: Option<Finalize>,
        hint: *mut c_void,
        result: *mut Ref,
    );
    fn napi_unwrap(env: Env, object: Value, result: *mut *mut c_void);
    fn napi_throw(env: Env, error: Value);
    fn napi_throw_error(env: Env, code: *const c_char, message: *const c_char);
    fn napi_get_and_clear_last_exception(env: Env, result: *mut Value);
    fn napi_is_arraybuffer(env: Env, value: Value, result: *mut bool);
    fn napi_get_typedarray_info(
        env: Env,
        value: Value,
        kind: *mut TypedarrayType,
        length: *mut usize,
        data: *mut *mut c_void,
        arraybuffer: *mut Value,
        byte_offset: *mut usize,
    );
    fn napi_call_function(
        env: Env,
        recv: Value,
        function: Value,
        argc: usize,
        argv: *const Value,
        result: *mut Value,
    );
    fn napi_create_reference(env: Env, value: Value, initial_refcount: u32, result: *mut Ref);
    fn napi_delete_reference(env: Env, reference: Ref);
    fn napi_get_reference_value(env: Env, reference: Ref, result: *mut Value);
    fn napi_create_promise(env: Env, deferred: *mut Deferred, result: *mut Value);
    fn napi_resolve_deferred(env: Env, deferred: Deferred, resolution: Value);
    fn napi_reject_deferred(env: Env, deferred: Deferred, rejection: Value);
    fn napi_type_tag_object(env: Env, value: Value, tag: *const TypeTag);
    fn napi_check_object_type_tag(env: Env, value: Value, tag: *const TypeTag, result: *mut bool);

    fn napi_create_buffer_copy(
        env: Env,
        length: usize,
        data: *const c_void,
        result_data: *mut *mut c_void,
        result: *mut Value,
    );
    fn napi_add_env_cleanup_hook(env: Env, hook: Option<CleanupHook>, arg: *mut c_void);
    fn napi_remove_env_cleanup_hook(env: Env, hook: Option<CleanupHook>, arg: *mut c_void);
    fn napi_create_threadsafe_function(
        env: Env,
        function: Value,
        resource: Value,
        resource_name: Value,
        max_queue_size: usize,
        initial_thread_count: usize,
        finalize_data: *mut c_void,
        finalize: Option<Finalize>,
        context: *mut c_void,
        call_js: Option<CallJs>,
        result: *mut ThreadsafeFunction,
    );
    fn napi_call_threadsafe_function(
        function: ThreadsafeFunction,
        data: *mut c_void,
        mode: TsfnCallMode,
    );
    fn napi_release_threadsafe_function(function: ThreadsafeFunction, mode: TsfnReleaseMode);
    fn napi_unref_threadsafe_function(env: Env, function: ThreadsafeFunction);
    fn napi_ref_threadsafe_function(env: Env, function: ThreadsafeFunction);
}

#[derive(Clone, Copy, Debug)]
pub(super) enum LoadError {
    HostUnavailable,
    MissingSymbol(&'static CStr),
    PinAddon,
}

static API: OnceLock<Result<Api, LoadError>> = OnceLock::new();

pub(super) fn load() -> Result<&'static Api, LoadError> {
    API.get_or_init(|| {
        let api = Api::from_host(&Host::current()?)?;
        pin_addon()?;
        Ok(api)
    })
    .as_ref()
    .map_err(|error| *error)
}

#[allow(
    clippy::expect_used,
    reason = "registration loads the ABI before installing callbacks"
)]
pub(super) fn api() -> &'static Api {
    load().expect("Node-API was loaded during addon registration")
}

/// # Safety
///
/// `env` must be the current environment given to addon registration.
pub(super) unsafe fn throw_load_error(env: Env, error: LoadError) {
    let Some(address) = Host::current()
        .ok()
        .and_then(|host| host.symbol(c"napi_throw_error"))
    else {
        return;
    };
    let message = match error {
        LoadError::HostUnavailable => "RentnerPDF could not locate the Node-API host".to_owned(),
        LoadError::MissingSymbol(symbol) => {
            format!(
                "RentnerPDF could not load Node-API symbol {}",
                symbol.to_string_lossy()
            )
        }
        LoadError::PinAddon => "RentnerPDF could not keep its native addon loaded".to_owned(),
    };
    let Ok(message) = CString::new(message) else {
        return;
    };
    // SAFETY: This export has the Node-API C calling convention and signature.
    let throw_error = unsafe {
        std::mem::transmute::<
            *mut c_void,
            unsafe extern "C" fn(Env, *const c_char, *const c_char) -> Status,
        >(address.as_ptr())
    };
    // SAFETY: We are in addon registration and the message is NUL-terminated.
    unsafe { throw_error(env, std::ptr::null(), message.as_ptr()) };
}

#[cfg(windows)]
struct Host([Option<NonNull<c_void>>; 3]);

#[cfg(unix)]
struct Host(NonNull<c_void>);

#[cfg(windows)]
fn pin_addon() -> Result<(), LoadError> {
    const PIN: u32 = 0x0000_0001;
    const FROM_ADDRESS: u32 = 0x0000_0004;
    let mut module = std::ptr::null_mut();
    // SAFETY: FROM_ADDRESS interprets API's address as an address inside the
    // addon DLL. PIN keeps the code mapped if a JavaScript worker unloads it
    // while a render is still running.
    let status =
        unsafe { GetModuleHandleExW(FROM_ADDRESS | PIN, (&raw const API).cast(), &mut module) };
    if status == 0 {
        return Err(LoadError::PinAddon);
    }
    Ok(())
}

#[cfg(windows)]
impl Host {
    fn current() -> Result<Self, LoadError> {
        fn loaded(name: &str) -> Option<NonNull<c_void>> {
            let name: Vec<_> = name.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: name is NUL-terminated. Only already loaded host modules are considered.
            NonNull::new(unsafe { GetModuleHandleW(name.as_ptr()) })
        }
        // SAFETY: A null name requests the main executable's process-lifetime handle.
        let exe = NonNull::new(unsafe { GetModuleHandleW(std::ptr::null()) });
        let modules = [exe, loaded("node.dll"), loaded("libnode.dll")];
        if modules.iter().all(Option::is_none) {
            return Err(LoadError::HostUnavailable);
        }
        Ok(Self(modules))
    }

    fn symbol(&self, name: &CStr) -> Option<NonNull<c_void>> {
        self.0.iter().flatten().find_map(|module| {
            // SAFETY: The host module is loaded and the symbol name is NUL-terminated.
            let address = unsafe { GetProcAddress(module.as_ptr(), name.as_ptr()) }?;
            NonNull::new(address as *mut c_void)
        })
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetModuleHandleExW(
        flags: u32,
        name_or_address: *const u16,
        module: *mut *mut c_void,
    ) -> c_int;
    fn GetProcAddress(
        module: *mut c_void,
        name: *const c_char,
    ) -> Option<unsafe extern "system" fn() -> isize>;
}

#[cfg(unix)]
impl Host {
    fn current() -> Result<Self, LoadError> {
        const RTLD_LAZY: c_int = 1;
        // SAFETY: A null name requests the main program and its global symbols.
        // Keep the handle open while the addon caches function pointers.
        NonNull::new(unsafe { dlopen(std::ptr::null(), RTLD_LAZY) })
            .map(Self)
            .ok_or(LoadError::HostUnavailable)
    }

    fn symbol(&self, name: &CStr) -> Option<NonNull<c_void>> {
        // SAFETY: The loader handle is valid and the symbol name is NUL-terminated.
        NonNull::new(unsafe { dlsym(self.0.as_ptr(), name.as_ptr()) })
    }
}

#[cfg(unix)]
fn pin_addon() -> Result<(), LoadError> {
    const RTLD_NOW: c_int = 2;
    // Use a private symbol so another addon's registration export cannot
    // interpose the address used to find this image.
    let image = image_at(pin_addon as *const c_void).ok_or(LoadError::PinAddon)?;
    if image.file.is_null() {
        return Err(LoadError::PinAddon);
    }
    // SAFETY: The loader's file name is a NUL-terminated path to the live image.
    let handle =
        NonNull::new(unsafe { dlopen(image.file, RTLD_NOW) }).ok_or(LoadError::PinAddon)?;
    // SAFETY: The handle is live and the symbol name is NUL-terminated.
    let resolved = unsafe { dlsym(handle.as_ptr(), c"napi_register_module_v1".as_ptr()) };
    if !image_at(resolved).is_some_and(|loaded| loaded.base == image.base) {
        // SAFETY: This reference came from our dlopen and will not be used.
        unsafe { dlclose(handle.as_ptr()) };
        return Err(LoadError::PinAddon);
    }
    // Retain this loader reference for the life of the process. A worker
    // can unload its reference while native code still owns a render job.
    Ok(())
}

#[cfg(unix)]
fn image_at(address: *const c_void) -> Option<DlInfo> {
    if address.is_null() {
        return None;
    }
    let mut image = std::mem::MaybeUninit::<DlInfo>::uninit();
    // SAFETY: dladdr looks up the address without dereferencing it and
    // initializes the output on success.
    if unsafe { dladdr(address, image.as_mut_ptr()) } == 0 {
        return None;
    }
    // SAFETY: The lookup succeeded and supplied all fields.
    Some(unsafe { image.assume_init() })
}

#[cfg(unix)]
#[repr(C)]
struct DlInfo {
    file: *const c_char,
    base: *mut c_void,
    symbol: *const c_char,
    symbol_address: *mut c_void,
}

#[cfg(unix)]
#[cfg_attr(any(target_os = "linux", target_os = "android"), link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
