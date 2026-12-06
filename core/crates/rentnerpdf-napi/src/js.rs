//! JavaScript handles and conversions within one Node-API callback scope.

use std::ffi::{CStr, c_void};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use crate::raw;

#[derive(Debug)]
pub(crate) enum Error {
    Api(raw::Status),
    Argument(&'static str),
    Internal(&'static str),
    Engine(rentnerpdf::Error),
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

pub(crate) fn check(status: raw::Status) -> Result<()> {
    if status == raw::OK {
        Ok(())
    } else {
        Err(Error::Api(status))
    }
}

// Node-API status codes are contiguous. Keep the Error.code strings exposed
// by the previous binding, in addition to the structured engine payload.
fn status_name(status: raw::Status) -> &'static str {
    const NAMES: &[&str] = &[
        "Ok",
        "InvalidArg",
        "ObjectExpected",
        "StringExpected",
        "NameExpected",
        "FunctionExpected",
        "NumberExpected",
        "BooleanExpected",
        "ArrayExpected",
        "GenericFailure",
        "PendingException",
        "Cancelled",
        "EscapeCalledTwice",
        "HandleScopeMismatch",
        "CallbackScopeMismatch",
        "QueueFull",
        "Closing",
        "BigintExpected",
        "DateExpected",
        "ArrayBufferExpected",
        "DetachableArraybufferExpected",
        "WouldDeadlock",
        "NoExternalBuffersAllowed",
    ];
    usize::try_from(status)
        .ok()
        .and_then(|index| NAMES.get(index))
        .copied()
        .unwrap_or("Unknown")
}

impl From<rentnerpdf::Error> for Error {
    fn from(error: rentnerpdf::Error) -> Self {
        Self::Engine(error)
    }
}

impl Error {
    pub(crate) fn internal(message: &'static str) -> Self {
        Self::Internal(message)
    }

    pub(crate) fn into_value<'js>(self, env: &Env<'js>) -> Result<Value<'js>> {
        match self {
            Self::Api(raw::PENDING_EXCEPTION) => env.value(|out| {
                // SAFETY: The host reported a pending exception in this environment.
                unsafe { (raw::api().napi_get_and_clear_last_exception)(env.raw, out) }
            }),
            Self::Api(status) => {
                env.coded_error(status_name(status), &format!("Node-API error {status}"))
            }
            Self::Argument(message) => env.coded_error("InvalidArg", message),
            Self::Internal(message) => env.error(message),
            Self::Engine(error) => crate::js_error(env, &error),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Value<'js> {
    raw: raw::Value,
    scope: PhantomData<&'js ()>,
}

impl Value<'_> {
    /// The handle belongs to the active callback scope.
    pub(crate) unsafe fn from_raw(raw: raw::Value) -> Self {
        Self {
            raw,
            scope: PhantomData,
        }
    }

    pub(crate) fn raw(self) -> raw::Value {
        self.raw
    }
}

pub(crate) struct Env<'js> {
    raw: raw::Env,
    scope: PhantomData<&'js mut ()>,
}

impl<'js> Env<'js> {
    /// The host supplied this environment for the current callback or module
    /// registration. No handle or environment may outlive that call.
    pub(crate) unsafe fn from_raw(raw: raw::Env) -> Self {
        Self {
            raw,
            scope: PhantomData,
        }
    }

    pub(crate) fn raw(&self) -> raw::Env {
        self.raw
    }

    fn value(&self, call: impl FnOnce(*mut raw::Value) -> raw::Status) -> Result<Value<'js>> {
        let mut out = ptr::null_mut();
        check(call(&mut out))?;
        if out.is_null() {
            return Err(Error::internal("Node-API returned an empty handle"));
        }
        // SAFETY: The successful call returned a value in this scope.
        Ok(unsafe { Value::from_raw(out) })
    }

    pub(crate) fn undefined(&self) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_get_undefined)(self.raw, out) })
    }

    pub(crate) fn object(&self) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_create_object)(self.raw, out) })
    }

    pub(crate) fn string(&self, value: &str) -> Result<Value<'js>> {
        // SAFETY: The string is readable for the supplied byte length.
        self.value(|out| unsafe {
            (raw::api().napi_create_string_utf8)(self.raw, value.as_ptr().cast(), value.len(), out)
        })
    }

    pub(crate) fn number(&self, value: f64) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_create_double)(self.raw, value, out) })
    }

    pub(crate) fn boolean(&self, value: bool) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_get_boolean)(self.raw, value, out) })
    }

    pub(crate) fn error(&self, text: &str) -> Result<Value<'js>> {
        self.coded_error("GenericFailure", text)
    }

    fn coded_error(&self, code: &str, text: &str) -> Result<Value<'js>> {
        let code = self.string(code)?;
        let text = self.string(text)?;
        // SAFETY: code and text are strings in this scope.
        self.value(|out| unsafe {
            (raw::api().napi_create_error)(self.raw, code.raw, text.raw, out)
        })
    }

    fn value_type(&self, value: Value<'js>) -> Result<raw::ValueType> {
        let mut kind = raw::UNDEFINED;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_typeof)(self.raw, value.raw, &mut kind) })?;
        Ok(kind)
    }

    pub(crate) fn optional(&self, value: Option<Value<'js>>) -> Result<Option<Value<'js>>> {
        match value {
            Some(value) if !matches!(self.value_type(value)?, raw::NULL | raw::UNDEFINED) => {
                Ok(Some(value))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn get(&self, object: Value<'js>, name: &CStr) -> Result<Value<'js>> {
        // SAFETY: The handles and terminated property name are valid during the call.
        self.value(|out| unsafe {
            (raw::api().napi_get_named_property)(self.raw, object.raw, name.as_ptr(), out)
        })
    }

    pub(crate) fn set(&self, object: Value<'js>, name: &CStr, value: Value<'js>) -> Result<()> {
        let mut field = property(name, raw::DEFAULT_JSPROPERTY);
        field.value = value.raw;
        self.define_properties(object, &[field])
    }

    pub(crate) fn set_key(&self, object: Value<'js>, key: &str, value: Value<'js>) -> Result<()> {
        let name = self.string(key)?;
        let mut field = property(c"", raw::DEFAULT_JSPROPERTY);
        field.utf8name = ptr::null();
        field.name = name.raw;
        field.value = value.raw;
        self.define_properties(object, &[field])
    }

    fn define_properties(
        &self,
        object: Value<'js>,
        fields: &[raw::PropertyDescriptor],
    ) -> Result<()> {
        // SAFETY: Descriptors point to live strings and values in this scope.
        check(unsafe {
            (raw::api().napi_define_properties)(self.raw, object.raw, fields.len(), fields.as_ptr())
        })
    }

    pub(crate) fn read_array<T>(
        &self,
        value: Value<'js>,
        mut read: impl FnMut(Value<'js>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut array = false;
        // SAFETY: value and the output slot are live in this scope.
        check(unsafe { (raw::api().napi_is_array)(self.raw, value.raw, &mut array) })?;
        if !array {
            return Err(Error::Argument("expected an array"));
        }
        let mut length = 0;
        // SAFETY: value is an array in this scope.
        check(unsafe { (raw::api().napi_get_array_length)(self.raw, value.raw, &mut length) })?;
        let mut values = Vec::new();
        for index in 0..length {
            // SAFETY: The array is rooted in this scope. The access may run JS.
            let item = self.value(|out| unsafe {
                (raw::api().napi_get_element)(self.raw, value.raw, index, out)
            })?;
            values.push(read(item)?);
        }
        Ok(values)
    }

    pub(crate) fn array<T>(
        &self,
        items: impl ExactSizeIterator<Item = T>,
        mut write: impl FnMut(T) -> Result<Value<'js>>,
    ) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        let array = self.value(|out| unsafe {
            (raw::api().napi_create_array_with_length)(self.raw, items.len(), out)
        })?;
        for (index, item) in items.enumerate() {
            let index =
                u32::try_from(index).map_err(|_| Error::internal("array index overflow"))?;
            let value = write(item)?;
            // SAFETY: The array and its element both live in this scope.
            check(unsafe { (raw::api().napi_set_element)(self.raw, array.raw, index, value.raw) })?;
        }
        Ok(array)
    }

    pub(crate) fn read_string(&self, value: Value<'js>) -> Result<String> {
        let mut length = 0;
        // SAFETY: A null buffer measures the UTF-8 output length.
        check(unsafe {
            (raw::api().napi_get_value_string_utf8)(
                self.raw,
                value.raw,
                ptr::null_mut(),
                0,
                &mut length,
            )
        })?;
        let capacity = length
            .checked_add(1)
            .ok_or_else(|| Error::internal("string length overflow"))?;
        let mut text = vec![0_u8; capacity];
        // SAFETY: The output buffer has capacity for the bytes and terminal NUL.
        check(unsafe {
            (raw::api().napi_get_value_string_utf8)(
                self.raw,
                value.raw,
                text.as_mut_ptr().cast(),
                capacity,
                &mut length,
            )
        })?;
        text.truncate(length);
        String::from_utf8(text).map_err(|_| Error::internal("Node-API returned invalid UTF-8"))
    }

    pub(crate) fn read_double(&self, value: Value<'js>) -> Result<f64> {
        let mut number = 0.0;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_get_value_double)(self.raw, value.raw, &mut number) })?;
        Ok(number)
    }

    pub(crate) fn read_u32(&self, value: Value<'js>) -> Result<u32> {
        let mut number = 0;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_get_value_uint32)(self.raw, value.raw, &mut number) })?;
        Ok(number)
    }

    pub(crate) fn read_bool(&self, value: Value<'js>) -> Result<bool> {
        let mut boolean = false;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_get_value_bool)(self.raw, value.raw, &mut boolean) })?;
        Ok(boolean)
    }

    fn typed_array(&self, value: Value<'js>) -> Result<ByteView<'js>> {
        let mut view = ByteView {
            len: 0,
            data: ptr::null(),
            backing: ptr::null_mut(),
            scope: PhantomData,
        };
        let mut kind = -1;
        let mut data = ptr::null_mut();
        // SAFETY: All requested outputs are initialised slots of the ABI types.
        check(unsafe {
            (raw::api().napi_get_typedarray_info)(
                self.raw,
                value.raw,
                &mut kind,
                &mut view.len,
                &mut data,
                &mut view.backing,
                ptr::null_mut(),
            )
        })?;
        if kind != raw::UINT8_ARRAY {
            return Err(Error::Argument("expected a Uint8Array"));
        }
        if view.len > isize::MAX as usize || (view.len != 0 && data.is_null()) {
            return Err(Error::Argument("invalid Uint8Array storage"));
        }
        view.data = data.cast();
        Ok(view)
    }

    pub(crate) fn byte_len(&self, value: Value<'js>) -> Result<usize> {
        self.typed_array(value).map(|view| view.len)
    }

    fn ordinary_buffer(&self, view: &ByteView<'js>) -> Result<bool> {
        if view.len == 0 {
            return Ok(true);
        }
        if view.backing.is_null() {
            return Err(Error::Argument("missing Uint8Array backing buffer"));
        }
        let mut ordinary = false;
        // SAFETY: The backing buffer is rooted in this scope by the typed array.
        check(unsafe { (raw::api().napi_is_arraybuffer)(self.raw, view.backing, &mut ordinary) })?;
        Ok(ordinary)
    }

    /// JavaScript copies shared backing stores with its shared-memory rules.
    /// Call this before borrowing any plain buffers.
    pub(crate) fn snapshot_shared(&self, value: Value<'js>) -> Result<Value<'js>> {
        let view = self.typed_array(value)?;
        if self.ordinary_buffer(&view)? {
            return Ok(value);
        }
        // SAFETY: The environment and output slot are valid during this call.
        let global = self.value(|out| unsafe { (raw::api().napi_get_global)(self.raw, out) })?;
        let constructor = self.get(global, c"Uint8Array")?;
        // SAFETY: Both handles are live during the call. Rust holds no byte slices.
        let copy = self.value(|out| unsafe {
            (raw::api().napi_new_instance)(self.raw, constructor.raw, 1, &value.raw, out)
        })?;
        let copied = self.typed_array(copy)?;
        if copied.len != view.len || !self.ordinary_buffer(&copied)? {
            return Err(Error::Argument("could not copy a shared Uint8Array"));
        }
        Ok(copy)
    }

    pub(crate) fn bytes(&mut self) -> Bytes<'_, 'js> {
        Bytes(self)
    }

    pub(crate) fn buffer(&self, bytes: Vec<u8>) -> Result<Value<'js>> {
        // SAFETY: The runtime copies the bytes before returning. Its Buffer
        // no longer depends on a Rust allocation or an addon finalizer.
        self.value(|out| unsafe {
            (raw::api().napi_create_buffer_copy)(
                self.raw,
                bytes.len(),
                bytes.as_ptr().cast(),
                ptr::null_mut(),
                out,
            )
        })
    }

    pub(crate) fn function(&self, name: &CStr, callback: raw::Callback) -> Result<Value<'js>> {
        // SAFETY: The name and callback are valid, and no callback data is needed.
        self.value(|out| unsafe {
            (raw::api().napi_create_function)(
                self.raw,
                name.as_ptr(),
                name.count_bytes(),
                Some(callback),
                ptr::null_mut(),
                out,
            )
        })
    }

    fn throw(&self, error: Error) {
        if matches!(error, Error::Api(raw::PENDING_EXCEPTION)) {
            return;
        }
        if let Ok(error) = error.into_value(self) {
            // SAFETY: error is a JavaScript value in this environment.
            let _ = unsafe { (raw::api().napi_throw)(self.raw, error.raw) };
        } else {
            // SAFETY: If an exception is already pending, Node keeps that exception.
            let _ = unsafe {
                (raw::api().napi_throw_error)(
                    self.raw,
                    ptr::null(),
                    c"RentnerPDF Node-API error".as_ptr(),
                )
            };
        }
    }
}

struct ByteView<'js> {
    len: usize,
    data: *const u8,
    backing: raw::Value,
    scope: PhantomData<&'js ()>,
}

/// Borrows the environment exclusively while any Rust slices are alive.
/// Only queries of the VM's backing storage are made in that period.
pub(crate) struct Bytes<'env, 'js>(&'env mut Env<'js>);

impl<'env, 'js> Bytes<'env, 'js> {
    pub(crate) fn view(&self, value: Value<'js>) -> Result<&'env [u8]> {
        let view = self.0.typed_array(value)?;
        if view.len == 0 {
            return Ok(&[]);
        }
        if !self.0.ordinary_buffer(&view)? {
            return Err(Error::Argument("expected an unshared byte view"));
        }
        // SAFETY: Node supplied a live, length-checked Uint8Array pointer.
        // Its plain buffer remains rooted and the borrowed environment prevents
        // JavaScript calls that could resize, detach or write it.
        Ok(unsafe { std::slice::from_raw_parts(view.data, view.len) })
    }
}

pub(crate) struct Args<'js, const N: usize> {
    pub(crate) this: Value<'js>,
    args: [raw::Value; N],
    len: usize,
    info: raw::CallbackInfo,
}

impl<'js, const N: usize> Args<'js, N> {
    pub(crate) fn arg(&self, index: usize) -> Option<Value<'js>> {
        let value = *self.args.get(..self.len)?.get(index)?;
        // SAFETY: Node returned each non-null argument in this scope.
        (!value.is_null()).then(|| unsafe { Value::from_raw(value) })
    }

    pub(crate) fn required(&self, index: usize) -> Result<Value<'js>> {
        self.arg(index)
            .ok_or(Error::Argument("missing a required argument"))
    }

    pub(crate) fn construct(&self, env: &Env<'js>) -> Result<()> {
        let mut target = ptr::null_mut();
        // SAFETY: info is the host's callback info for this call.
        check(unsafe { (raw::api().napi_get_new_target)(env.raw, self.info, &mut target) })?;
        if target.is_null() {
            return Err(Error::Argument("use new to construct this class"));
        }
        Ok(())
    }
}

/// Enter with an environment from a Node-API registration or callback.
pub(crate) unsafe fn scoped(
    raw_env: raw::Env,
    call: impl for<'js> FnOnce(&mut Env<'js>) -> Result<Value<'js>>,
) -> raw::Value {
    if raw_env.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller guarantees a live Node-API callback scope.
    let mut env = unsafe { Env::from_raw(raw_env) };
    let result = catch_unwind(AssertUnwindSafe(|| call(&mut env))).unwrap_or_else(|_| {
        Err(rentnerpdf::Error::new(
            rentnerpdf::ErrorCode::Internal,
            "the native binding panicked",
        )
        .into())
    });
    match result {
        Ok(value) => value.raw,
        Err(error) => {
            env.throw(error);
            ptr::null_mut()
        }
    }
}

/// Enter with the environment and callback info supplied by Node-API.
pub(crate) unsafe fn invoke<const N: usize>(
    raw_env: raw::Env,
    info: raw::CallbackInfo,
    call: impl for<'js> FnOnce(&mut Env<'js>, Args<'js, N>) -> Result<Value<'js>>,
) -> raw::Value {
    // SAFETY: The caller supplies both handles from the same host callback.
    unsafe {
        scoped(raw_env, |env| {
            let mut argc = N;
            let mut args = [ptr::null_mut(); N];
            let mut this = ptr::null_mut();
            let argv = if N == 0 {
                ptr::null_mut()
            } else {
                args.as_mut_ptr()
            };
            check((raw::api().napi_get_cb_info)(
                env.raw,
                info,
                &mut argc,
                argv,
                &mut this,
                ptr::null_mut(),
            ))?;
            call(
                env,
                Args {
                    this: Value::from_raw(this),
                    args,
                    len: argc.min(N),
                    info,
                },
            )
        })
    }
}

fn property(name: &CStr, attributes: raw::PropertyAttributes) -> raw::PropertyDescriptor {
    raw::PropertyDescriptor {
        utf8name: name.as_ptr(),
        name: ptr::null_mut(),
        method: None,
        getter: None,
        setter: None,
        value: ptr::null_mut(),
        attributes,
        data: ptr::null_mut(),
    }
}

pub(crate) fn method(name: &'static CStr, callback: raw::Callback) -> raw::PropertyDescriptor {
    let mut descriptor = property(name, raw::DEFAULT_JSPROPERTY);
    descriptor.method = Some(callback);
    descriptor
}

pub(crate) fn getter(name: &'static CStr, callback: raw::Callback) -> raw::PropertyDescriptor {
    let mut descriptor = property(name, raw::ENUMERABLE | raw::CONFIGURABLE);
    descriptor.getter = Some(callback);
    descriptor
}

pub(crate) struct Class<T> {
    name: &'static CStr,
    tag: raw::TypeTag,
    kind: PhantomData<fn() -> T>,
}

impl<T: 'static> Class<T> {
    /// A tag is reserved for one Rust type across the entire addon.
    pub(crate) const unsafe fn new(name: &'static CStr, lower: u64, upper: u64) -> Self {
        Self {
            name,
            tag: raw::TypeTag { lower, upper },
            kind: PhantomData,
        }
    }

    pub(crate) fn define<'js>(
        &self,
        env: &Env<'js>,
        constructor: raw::Callback,
        fields: &[raw::PropertyDescriptor],
    ) -> Result<Value<'js>> {
        // SAFETY: The names, fields and constructor live through class definition.
        env.value(|out| unsafe {
            (raw::api().napi_define_class)(
                env.raw,
                self.name.as_ptr(),
                self.name.count_bytes(),
                Some(constructor),
                ptr::null_mut(),
                fields.len(),
                fields.as_ptr(),
                out,
            )
        })
    }

    fn image_tag(&'static self) -> raw::TypeTag {
        // Distinct loaded builds must never unwrap each other's Rust objects,
        // even when they use the same class name and fixed tag values.
        raw::TypeTag {
            lower: self.tag.lower,
            upper: self.tag.upper ^ (ptr::from_ref(self) as usize as u64),
        }
    }

    pub(crate) fn wrap<'js>(
        &'static self,
        env: &Env<'js>,
        object: Value<'js>,
        value: T,
    ) -> Result<()> {
        // SAFETY: This instance gets the tag reserved for T before wrapping.
        check(unsafe {
            (raw::api().napi_type_tag_object)(env.raw, object.raw, &self.image_tag())
        })?;
        let native = Rc::into_raw(Rc::new(value));
        // SAFETY: The raw Rc is transferred only if wrapping succeeds.
        let status = unsafe {
            (raw::api().napi_wrap)(
                env.raw,
                object.raw,
                native.cast_mut().cast(),
                Some(drop_native::<T>),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if status != raw::OK {
            // SAFETY: No host owner was installed.
            drop(unsafe { Rc::from_raw(native) });
        }
        check(status)
    }

    pub(crate) fn unwrap<'js>(&'static self, env: &Env<'js>, object: Value<'js>) -> Result<Rc<T>> {
        let mut tagged = false;
        // SAFETY: No pointer is interpreted until the type tag has been checked.
        check(unsafe {
            (raw::api().napi_check_object_type_tag)(
                env.raw,
                object.raw,
                &self.image_tag(),
                &mut tagged,
            )
        })?;
        if !tagged {
            return Err(Error::Argument("invalid native object"));
        }
        let mut pointer = ptr::null_mut();
        // SAFETY: The tagged object is live on its owning JavaScript thread.
        check(unsafe { (raw::api().napi_unwrap)(env.raw, object.raw, &mut pointer) })?;
        let native =
            NonNull::new(pointer.cast::<T>()).ok_or(Error::Argument("missing native object"))?;
        // SAFETY: The wrapper owns one Rc<T>. Take our own reference without
        // borrowing Rust state across any subsequent JavaScript calls.
        Ok(unsafe {
            Rc::increment_strong_count(native.as_ptr());
            Rc::from_raw(native.as_ptr())
        })
    }
}

unsafe extern "C" fn drop_native<T>(_: raw::Env, data: *mut c_void, _: *mut c_void) {
    // SAFETY: The host gives back the single Rc installed by Class::<T>::wrap.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Rc::from_raw(data.cast::<T>()) })
    }));
}
