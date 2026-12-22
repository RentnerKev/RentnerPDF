//! What is valid during one Node-API callback: the environment, its values,
//! the arguments of the call and the native values that objects wrap.
//!
//! The types carry the validity that Node-API asks for. An [`Env`] exists
//! only while its callback runs, on the thread that runs it, and a
//! [`Value`] cannot leave that callback. Calls that need nothing else are
//! safe methods, made in one place, the table below.

use std::any::Any;
use std::cell::Cell;
use std::ffi::{CStr, c_int, c_void};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use super::js::{Error, Result, check};
use super::raw;

/// A JavaScript value of the running callback.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(super) struct Value<'js> {
    raw: raw::Value,
    scope: PhantomData<&'js ()>,
}

impl Value<'_> {
    /// # Safety
    ///
    /// `raw` belongs to the running callback, and `'js` ends with it.
    pub(super) unsafe fn from_raw(raw: raw::Value) -> Self {
        Self {
            raw,
            scope: PhantomData,
        }
    }

    pub(super) fn raw(self) -> raw::Value {
        self.raw
    }
}

/// The environment of the running callback.
pub(super) struct Env<'js> {
    raw: raw::Env,
    /// Counts the calls that may have run JavaScript, which can resize,
    /// detach or replace the storage of a byte view.
    revision: Cell<u64>,
    scope: PhantomData<&'js mut ()>,
}

impl Env<'_> {
    /// # Safety
    ///
    /// The host supplied `raw` for the callback that is running on this
    /// thread, and `'js` ends with it.
    pub(super) unsafe fn from_raw(raw: raw::Env) -> Self {
        Self {
            raw,
            revision: Cell::new(0),
            scope: PhantomData,
        }
    }

    pub(super) fn raw(&self) -> raw::Env {
        self.raw
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// The effect of a call that cannot run JavaScript.
    #[expect(clippy::unused_self, reason = "the table names both effects alike")]
    fn quiet(&self) {}

    /// The effect of a call that can run JavaScript, such as a getter.
    pub(super) fn runs_js(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }
}

/// A result that Node-API writes to an output slot.
trait Output: Sized {
    type Slot;
    const EMPTY: Self::Slot;

    /// # Safety
    ///
    /// The slot is empty, or a call in the running callback has written it,
    /// and the result does not outlive that callback.
    unsafe fn read(slot: Self::Slot) -> Result<Self>;
}

impl Output for Value<'_> {
    type Slot = raw::Value;
    const EMPTY: raw::Value = ptr::null_mut();

    unsafe fn read(slot: raw::Value) -> Result<Self> {
        if slot.is_null() {
            return Err(Error::Internal("Node-API returned an empty handle"));
        }
        Ok(Self {
            raw: slot,
            scope: PhantomData,
        })
    }
}

impl Output for Option<Value<'_>> {
    type Slot = raw::Value;
    const EMPTY: raw::Value = ptr::null_mut();

    unsafe fn read(slot: raw::Value) -> Result<Self> {
        Ok((!slot.is_null()).then_some(Value {
            raw: slot,
            scope: PhantomData,
        }))
    }
}

macro_rules! plain_output {
    ($($type:ty = $empty:expr;)*) => {
        $(impl Output for $type {
            type Slot = Self;
            const EMPTY: Self = $empty;

            unsafe fn read(slot: Self) -> Result<Self> {
                Ok(slot)
            }
        })*
    };
}

plain_output! {
    bool = false;
    c_int = 0;
    f64 = 0.0;
    u32 = 0;
    raw::Ref = ptr::null_mut();
    *mut c_void = ptr::null_mut();
}

/// Safe methods for the calls whose arguments are valid by their types:
/// `effect method(arguments) -> result = function(raw arguments);`, without
/// a result for functions that have none.
macro_rules! calls {
    ($visibility:vis methods; $(
        $effect:ident $method:ident($($arg:ident: $type:ty),*) $(-> $output:ty)?
            = $function:ident($($raw:expr),*);
    )*) => {
        impl<'js> Env<'js> {
            $(
                $visibility fn $method(&self $(, $arg: $type)*) -> calls!(@result $($output)?) {
                    self.$effect();
                    calls!(@call self $function($($raw),*) $(-> $output)?)
                }
            )*
        }
    };
    (@result) => { Result<()> };
    (@result $output:ty) => { Result<$output> };
    (@call $env:ident $function:ident($($raw:expr),*)) => {
        // SAFETY: As below, for a function without an output.
        check(unsafe { (raw::api().$function)($env.raw, $($raw),*) })
    };
    (@call $env:ident $function:ident($($raw:expr),*) -> $output:ty) => {{
        let mut slot = <$output as Output>::EMPTY;
        // SAFETY: The environment is the one of the running callback, and
        // every handle is a `Value` or `CallbackInfo` of it. A pointer in the
        // table comes from an argument that this method borrows, and a length
        // from the same argument. Node-API checks the JavaScript types of
        // handles itself, copies what it keeps and writes only the slot. The
        // lifetime `'js` ties the result to the callback.
        unsafe {
            check((raw::api().$function)($env.raw, $($raw,)* &mut slot))?;
            <$output as Output>::read(slot)
        }
    }};
}

calls! {
    pub(super) methods;

    quiet undefined() -> Value<'js> = napi_get_undefined();
    quiet global() -> Value<'js> = napi_get_global();
    quiet boolean(value: bool) -> Value<'js> = napi_get_boolean(value);
    quiet number(value: f64) -> Value<'js> = napi_create_double(value);
    quiet string(text: &str) -> Value<'js>
        = napi_create_string_utf8(text.as_ptr().cast(), text.len());
    quiet object() -> Value<'js> = napi_create_object();
    quiet array_of_length(length: usize) -> Value<'js> = napi_create_array_with_length(length);
    // Node and Bun mark external Buffers untransferable. A copy keeps PDFs
    // transferable through structured cloning and worker messages.
    quiet buffer_copy(bytes: &[u8]) -> Value<'js>
        = napi_create_buffer_copy(bytes.len(), bytes.as_ptr().cast(), ptr::null_mut());
    quiet function(name: &CStr, callback: Callback) -> Value<'js>
        = napi_create_function(name.as_ptr(), name.count_bytes(), Some(callback.0), ptr::null_mut());
    quiet class(name: &CStr, constructor: Callback, fields: &[Field<'js>]) -> Value<'js>
        = napi_define_class(
            name.as_ptr(), name.count_bytes(), Some(constructor.0), ptr::null_mut(),
            fields.len(), fields.as_ptr().cast()
        );

    quiet value_type(value: Value<'js>) -> raw::ValueType = napi_typeof(value.raw);
    quiet is_array(value: Value<'js>) -> bool = napi_is_array(value.raw);
    quiet is_arraybuffer(value: Value<'js>) -> bool = napi_is_arraybuffer(value.raw);
    quiet array_length(array: Value<'js>) -> u32 = napi_get_array_length(array.raw);
    quiet read_double(value: Value<'js>) -> f64 = napi_get_value_double(value.raw);
    quiet read_bool(value: Value<'js>) -> bool = napi_get_value_bool(value.raw);

    quiet clear_exception() -> Value<'js> = napi_get_and_clear_last_exception();
    quiet throw_value(error: Value<'js>) = napi_throw(error.raw);
    quiet strong_reference(value: Value<'js>) -> raw::Ref = napi_create_reference(value.raw, 1);

    // Setters, getters, proxies and constructors are JavaScript.
    // Without a code, which hosts set like an assignment: a setter of
    // `Object.prototype` would run and could throw.
    runs_js error_object(message: Value<'js>) -> Value<'js>
        = napi_create_error(ptr::null_mut(), message.raw);
    runs_js throw_message(message: &CStr) = napi_throw_error(ptr::null(), message.as_ptr());
    runs_js get(object: Value<'js>, name: &CStr) -> Value<'js>
        = napi_get_named_property(object.raw, name.as_ptr());
    runs_js element(array: Value<'js>, index: u32) -> Value<'js> = napi_get_element(array.raw, index);
    runs_js set_element(array: Value<'js>, index: u32, value: Value<'js>)
        = napi_set_element(array.raw, index, value.raw);
    runs_js define(object: Value<'js>, fields: &[Field<'js>])
        = napi_define_properties(object.raw, fields.len(), fields.as_ptr().cast());
    runs_js construct(constructor: Value<'js>, args: &[Value<'js>]) -> Value<'js>
        = napi_new_instance(constructor.raw, args.len(), args.as_ptr().cast());
    runs_js call_function(this: Value<'js>, function: Value<'js>, args: &[Value<'js>]) -> Option<Value<'js>>
        = napi_call_function(this.raw, function.raw, args.len(), args.as_ptr().cast());
}

// Private, because `Env::unwrap` relies on the tags that `Env::wrap` sets.
calls! {
    methods;

    quiet new_target(info: CallbackInfo<'js>) -> Option<Value<'js>> = napi_get_new_target(info.0);
    quiet set_type_tag(object: Value<'js>, tag: &raw::TypeTag) = napi_type_tag_object(object.raw, tag);
    quiet has_type_tag(object: Value<'js>, tag: &raw::TypeTag) -> bool
        = napi_check_object_type_tag(object.raw, tag);
    quiet wrapped(object: Value<'js>) -> *mut c_void = napi_unwrap(object.raw);
}

impl<'js> Env<'js> {
    /// Writes a string as UTF-8 to `buffer`, whose last byte is for a NUL,
    /// and returns the written length; an empty `buffer` measures the whole
    /// string.
    pub(super) fn string_bytes(&self, value: Value<'js>, buffer: &mut [u8]) -> Result<usize> {
        let mut length = 0;
        let output = if buffer.is_empty() {
            ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        // SAFETY: The handle belongs to this callback. Node-API writes at
        // most `buffer.len()` bytes, or only the length without a buffer.
        check(unsafe {
            (raw::api().napi_get_value_string_utf8)(
                self.raw,
                value.raw,
                output,
                buffer.len(),
                &mut length,
            )
        })?;
        Ok(length)
    }

    /// Gives `object` a native value, which [`Env::unwrap`] returns. The
    /// object owns it until it is collected.
    pub(super) fn wrap<T: 'static>(&self, object: Value<'js>, value: T) -> Result<()> {
        let native: Native = Rc::new(value);
        let native = Box::into_raw(Box::new(native));
        // SAFETY: The handle belongs to this callback. On success the object
        // owns the box and gives it back to `drop_native` once.
        let status = unsafe {
            (raw::api().napi_wrap)(
                self.raw,
                object.raw,
                native.cast(),
                Some(drop_native),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if let Err(error) = check(status) {
            // SAFETY: The call failed, so nothing else owns the box.
            drop(unsafe { Box::from_raw(native) });
            return Err(error);
        }
        // Last, so that a tagged object always wraps a `Native` of this
        // library: wrapping an object fails if it already wraps something.
        self.set_type_tag(object, &native_tag())
    }

    /// The value that [`Env::wrap`] gave `object`, if it is a `T`.
    pub(super) fn unwrap<T: 'static>(&self, object: Value<'js>) -> Result<Rc<T>> {
        if !self.has_type_tag(object, &native_tag())? {
            return Err(Error::Argument("invalid native object"));
        }
        let native = NonNull::new(self.wrapped(object)?.cast::<Native>())
            .ok_or(Error::Argument("missing native object"))?;
        // SAFETY: The tag shows that the pointer comes from `wrap`. The object
        // is alive and owns the box, which only its own thread reaches. The
        // clone ends the borrow before any other JavaScript can run.
        let native = Rc::clone(unsafe { native.as_ref() });
        native
            .downcast()
            .map_err(|_| Error::Argument("invalid native object"))
    }
}

/// What a wrapping object points to: a thin pointer to a value of any type.
type Native = Rc<dyn Any>;

/// Marks the objects of [`Env::wrap`]. Other copies of this library in the
/// process, which may have other types, get other tags from the address of
/// their function table. Copies stay loaded, so no address is used again.
fn native_tag() -> raw::TypeTag {
    let library = ptr::from_ref(raw::api()).addr() as u64;
    raw::TypeTag {
        lower: 0x383c_a205_d61b_4b70,
        upper: 0x9924_776c_ba87_4d9b ^ library,
    }
}

unsafe extern "C" fn drop_native(_: raw::Env, native: *mut c_void, _: *mut c_void) {
    // SAFETY: The host gives back the box that `wrap` installed, once and on
    // the thread of its environment.
    let native = unsafe { Box::from_raw(native.cast::<Native>()) };
    let _ = catch_unwind(AssertUnwindSafe(|| drop(native)));
}

/// The callback info of the running callback.
#[derive(Clone, Copy)]
pub(super) struct CallbackInfo<'js>(raw::CallbackInfo, PhantomData<&'js ()>);

/// `this` and the first `N` arguments of a call.
pub(super) struct Args<'js, const N: usize> {
    pub(super) this: Value<'js>,
    args: [Option<Value<'js>>; N],
    info: CallbackInfo<'js>,
}

impl<'js, const N: usize> Args<'js, N> {
    /// # Safety
    ///
    /// The host supplied `info` for the callback of `env`.
    unsafe fn read(env: &Env<'js>, info: raw::CallbackInfo) -> Result<Self> {
        let mut count = N;
        let mut args = [ptr::null_mut(); N];
        let mut this = ptr::null_mut();
        let output = if N == 0 {
            ptr::null_mut()
        } else {
            args.as_mut_ptr()
        };
        // SAFETY: The caller vouches for `info`. `output` has room for the `N`
        // handles that `count` asks for, and `this` belongs to the callback.
        let this = unsafe {
            check((raw::api().napi_get_cb_info)(
                env.raw,
                info,
                &mut count,
                output,
                &mut this,
                ptr::null_mut(),
            ))?;
            Output::read(this)?
        };
        let args = std::array::from_fn(|index| {
            let raw = args[index];
            (index < count && !raw.is_null()).then_some(Value {
                raw,
                scope: PhantomData,
            })
        });
        Ok(Self {
            this,
            args,
            info: CallbackInfo(info, PhantomData),
        })
    }

    pub(super) fn arg(&self, index: usize) -> Option<Value<'js>> {
        self.args.get(index).copied().flatten()
    }

    pub(super) fn required(&self, index: usize) -> Result<Value<'js>> {
        self.arg(index)
            .ok_or(Error::Argument("missing a required argument"))
    }

    /// Fails unless JavaScript called the function with `new`.
    pub(super) fn require_new(&self, env: &Env<'js>) -> Result<()> {
        match env.new_target(self.info)? {
            Some(_) => Ok(()),
            None => Err(Error::Argument("use new to construct this class")),
        }
    }
}

/// A Rust function that JavaScript calls with up to `N` arguments.
pub(super) trait Function<const N: usize>: 'static {
    fn call<'js>(env: &mut Env<'js>, args: Args<'js, N>) -> Result<Value<'js>>;
}

/// A [`Function`] as a function pointer of Node-API.
#[derive(Clone, Copy)]
pub(super) struct Callback(raw::Callback);

impl Callback {
    pub(super) fn new<const N: usize, F: Function<N>>(_: F) -> Self {
        Self(enter::<N, F>)
    }
}

unsafe extern "C" fn enter<const N: usize, F: Function<N>>(
    env: raw::Env,
    info: raw::CallbackInfo,
) -> raw::Value {
    // SAFETY: Node-API calls this function with its environment and callback
    // info, and both stay valid until it returns.
    unsafe { scoped(env, |env| F::call(env, Args::read(env, info)?)) }
}

/// Runs `call` in the callback that is running. An error or panic becomes a
/// JavaScript exception.
///
/// # Safety
///
/// `env` is null, or the host supplied it for the running callback.
pub(super) unsafe fn scoped(
    env: raw::Env,
    call: impl for<'js> FnOnce(&mut Env<'js>) -> Result<Value<'js>>,
) -> raw::Value {
    if env.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller vouches for the environment, and `call` works for
    // every `'js`, so nothing of it leaves the closure.
    let mut env = unsafe { Env::from_raw(env) };
    let result = catch_unwind(AssertUnwindSafe(|| call(&mut env))).unwrap_or_else(|_| {
        Err(crate::Error::new(crate::ErrorCode::Internal, "the native binding panicked").into())
    });
    match result {
        Ok(value) => value.raw,
        Err(error) => {
            env.throw(error);
            ptr::null_mut()
        }
    }
}

/// A property for [`Env::define`] and [`Env::class`].
#[repr(transparent)]
pub(super) struct Field<'js>(
    raw::PropertyDescriptor,
    PhantomData<(&'js (), &'static CStr)>,
);

impl<'js> Field<'js> {
    fn new(name: &'static CStr, attributes: raw::PropertyAttributes) -> Self {
        Self(
            raw::PropertyDescriptor {
                utf8name: name.as_ptr(),
                name: ptr::null_mut(),
                method: None,
                getter: None,
                setter: None,
                value: ptr::null_mut(),
                attributes,
                data: ptr::null_mut(),
            },
            PhantomData,
        )
    }

    pub(super) fn named(name: &'static CStr, value: Value<'js>) -> Self {
        let mut field = Self::new(name, raw::DEFAULT_JSPROPERTY);
        field.0.value = value.raw;
        field
    }

    /// A property whose name is a JavaScript string.
    pub(super) fn keyed(name: Value<'js>, value: Value<'js>) -> Self {
        let mut field = Self::named(c"", value);
        field.0.utf8name = ptr::null();
        field.0.name = name.raw;
        field
    }

    pub(super) fn method<const N: usize>(name: &'static CStr, method: impl Function<N>) -> Self {
        let mut field = Self::new(name, raw::DEFAULT_JSPROPERTY);
        field.0.method = Some(Callback::new(method).0);
        field
    }

    pub(super) fn getter<const N: usize>(name: &'static CStr, getter: impl Function<N>) -> Self {
        let mut field = Self::new(name, raw::ENUMERABLE | raw::CONFIGURABLE);
        field.0.getter = Some(Callback::new(getter).0);
        field
    }
}
