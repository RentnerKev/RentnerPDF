//! JavaScript handles and conversions within one Node-API callback scope.

use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use super::raw;

#[derive(Debug)]
pub(super) enum Error {
    Api(raw::Status),
    Argument(&'static str),
    Internal(&'static str),
    Engine(crate::Error),
}

pub(super) type Result<T> = std::result::Result<T, Error>;

pub(super) fn check(status: raw::Status) -> Result<()> {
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

impl From<crate::Error> for Error {
    fn from(error: crate::Error) -> Self {
        Self::Engine(error)
    }
}

impl Error {
    pub(super) fn internal(message: &'static str) -> Self {
        Self::Internal(message)
    }

    pub(super) fn into_value<'js>(self, env: &Env<'js>) -> Result<Value<'js>> {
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
            Self::Engine(error) => super::js_error(env, &error),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Value<'js> {
    raw: raw::Value,
    scope: PhantomData<&'js ()>,
}

impl Value<'_> {
    /// The handle belongs to the active callback scope.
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

pub(super) struct Env<'js> {
    raw: raw::Env,
    revision: Cell<u64>,
    scope: PhantomData<&'js mut ()>,
}

impl<'js> Env<'js> {
    /// The host supplied this environment for the current callback or module
    /// registration. No handle or environment may outlive that call.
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

    fn value(&self, call: impl FnOnce(*mut raw::Value) -> raw::Status) -> Result<Value<'js>> {
        let mut out = ptr::null_mut();
        check(call(&mut out))?;
        if out.is_null() {
            return Err(Error::internal("Node-API returned an empty handle"));
        }
        // SAFETY: The successful call returned a value in this scope.
        Ok(unsafe { Value::from_raw(out) })
    }

    pub(super) fn undefined(&self) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_get_undefined)(self.raw, out) })
    }

    pub(super) fn object(&self) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_create_object)(self.raw, out) })
    }

    pub(super) fn string(&self, value: &str) -> Result<Value<'js>> {
        // SAFETY: The string is readable for the supplied byte length.
        self.value(|out| unsafe {
            (raw::api().napi_create_string_utf8)(self.raw, value.as_ptr().cast(), value.len(), out)
        })
    }

    pub(super) fn number(&self, value: f64) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_create_double)(self.raw, value, out) })
    }

    pub(super) fn boolean(&self, value: bool) -> Result<Value<'js>> {
        // SAFETY: The environment and output slot are valid during this call.
        self.value(|out| unsafe { (raw::api().napi_get_boolean)(self.raw, value, out) })
    }

    pub(super) fn error(&self, text: &str) -> Result<Value<'js>> {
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

    pub(super) fn optional(&self, value: Option<Value<'js>>) -> Result<Option<Value<'js>>> {
        match value {
            Some(value) if !matches!(self.value_type(value)?, raw::NULL | raw::UNDEFINED) => {
                Ok(Some(value))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn get(&self, object: Value<'js>, name: &CStr) -> Result<Value<'js>> {
        self.invalidate_byte_views();
        // SAFETY: The handles and terminated property name are valid during the call.
        self.value(|out| unsafe {
            (raw::api().napi_get_named_property)(self.raw, object.raw, name.as_ptr(), out)
        })
    }

    pub(super) fn set(
        &self,
        object: Value<'js>,
        name: &'static CStr,
        value: Value<'js>,
    ) -> Result<()> {
        self.define(object, &[Field::named(name, value)])
    }

    pub(super) fn object_with(&self, fields: &[Field<'js>]) -> Result<Value<'js>> {
        let object = self.object()?;
        self.define(object, fields)?;
        Ok(object)
    }

    pub(super) fn string_key(&self, key: &str, value: &str) -> Result<Field<'js>> {
        let name = self.string(key)?;
        let value = self.string(value)?;
        let mut raw = property(c"", raw::DEFAULT_JSPROPERTY);
        raw.utf8name = ptr::null();
        raw.name = name.raw;
        raw.value = value.raw;
        Ok(Field(raw, PhantomData))
    }

    pub(super) fn object_with_optional<const N: usize>(
        &self,
        fields: [Option<Field<'js>>; N],
    ) -> Result<Value<'js>> {
        let object = self.object()?;
        let mut subset: [_; N] = std::array::from_fn(|_| Field::named(c"", object));
        let mut count = 0;
        for field in fields.into_iter().flatten() {
            subset[count] = field;
            count += 1;
        }
        self.define(object, &subset[..count])?;
        Ok(object)
    }

    pub(super) fn define(&self, object: Value<'js>, fields: &[Field<'js>]) -> Result<()> {
        // SAFETY: Descriptors point to live strings and values in this scope.
        check(unsafe {
            (raw::api().napi_define_properties)(
                self.raw,
                object.raw,
                fields.len(),
                fields.as_ptr().cast(),
            )
        })
    }

    pub(super) fn read_array<T>(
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
            self.invalidate_byte_views();
            // SAFETY: The array is rooted in this scope. The access may run JS.
            let item = self.value(|out| unsafe {
                (raw::api().napi_get_element)(self.raw, value.raw, index, out)
            })?;
            values.push(read(item)?);
        }
        Ok(values)
    }

    pub(super) fn array<T>(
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

    pub(super) fn read_string(&self, value: Value<'js>) -> Result<String> {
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

    pub(super) fn read_double(&self, value: Value<'js>) -> Result<f64> {
        let mut number = 0.0;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_get_value_double)(self.raw, value.raw, &mut number) })?;
        Ok(number)
    }

    pub(super) fn read_bool(&self, value: Value<'js>) -> Result<bool> {
        let mut boolean = false;
        // SAFETY: value and the output slot are valid in this scope.
        check(unsafe { (raw::api().napi_get_value_bool)(self.raw, value.raw, &mut boolean) })?;
        Ok(boolean)
    }

    fn invalidate_byte_views(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }

    /// Validate before invoking another argument getter. Length and backing
    /// storage are only inspected after the getters finish.
    pub(super) fn require_byte_kind(&self, value: Value<'js>) -> Result<()> {
        let mut kind = -1;
        // SAFETY: The handle and type output are live. No storage is requested.
        check(unsafe {
            (raw::api().napi_get_typedarray_info)(
                self.raw,
                value.raw,
                &mut kind,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        })?;
        check_byte_kind(kind)
    }

    pub(super) fn inspect_bytes(&self, value: Value<'js>) -> Result<ByteView<'js>> {
        let mut view = ByteView {
            value,
            revision: self.revision.get(),
            len: 0,
            data: ptr::null(),
            ordinary: true,
        };
        let mut kind = -1;
        let mut data = ptr::null_mut();
        let mut backing = ptr::null_mut();
        // SAFETY: All requested outputs are initialised slots of the ABI types.
        check(unsafe {
            (raw::api().napi_get_typedarray_info)(
                self.raw,
                value.raw,
                &mut kind,
                &mut view.len,
                &mut data,
                &mut backing,
                ptr::null_mut(),
            )
        })?;
        check_byte_kind(kind)?;
        if view.len > isize::MAX as usize || (view.len != 0 && data.is_null()) {
            return Err(Error::Argument("invalid Uint8Array storage"));
        }
        if view.len != 0 {
            if backing.is_null() {
                return Err(Error::Argument("missing Uint8Array backing buffer"));
            }
            // SAFETY: The backing buffer is rooted in this scope by the typed array.
            check(unsafe {
                (raw::api().napi_is_arraybuffer)(self.raw, backing, &mut view.ordinary)
            })?;
        }
        view.data = data.cast();
        Ok(view)
    }

    fn current_view(&self, view: ByteView<'js>) -> Result<ByteView<'js>> {
        if view.revision == self.revision.get() {
            Ok(view)
        } else {
            self.inspect_bytes(view.value)
        }
    }

    /// JavaScript copies shared backing stores with its shared-memory rules.
    /// Call this before borrowing any plain buffers.
    pub(super) fn snapshot_shared(&mut self, view: ByteView<'js>) -> Result<ByteView<'js>> {
        let view = self.current_view(view)?;
        if view.ordinary {
            return Ok(view);
        }
        // SAFETY: The environment and output slot are valid during this call.
        let global = self.value(|out| unsafe { (raw::api().napi_get_global)(self.raw, out) })?;
        let constructor = self.get(global, c"Uint8Array")?;
        self.invalidate_byte_views();
        // SAFETY: Both handles are live during the call. Rust holds no byte slices.
        let copy = self.value(|out| unsafe {
            (raw::api().napi_new_instance)(self.raw, constructor.raw, 1, &view.value.raw, out)
        })?;
        let copied = self.inspect_bytes(copy)?;
        if copied.len != view.len || !copied.ordinary {
            return Err(Error::Argument("could not copy a shared Uint8Array"));
        }
        Ok(copied)
    }

    pub(super) fn bytes(&mut self) -> Bytes<'_, 'js> {
        Bytes(self)
    }

    pub(super) fn buffer(&self, bytes: Vec<u8>) -> Result<Value<'js>> {
        // Node and Bun mark external Buffers untransferable. Keep PDF backing
        // stores transferable through structured cloning and worker messages.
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

    pub(super) fn function(&self, name: &CStr, callback: raw::Callback) -> Result<Value<'js>> {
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

    /// `value` if it is a function, else the argument error `message`.
    pub(super) fn require_function(
        &self,
        value: Value<'js>,
        message: &'static str,
    ) -> Result<Value<'js>> {
        if self.value_type(value)? == raw::FUNCTION {
            Ok(value)
        } else {
            Err(Error::Argument(message))
        }
    }

    /// A strong reference that keeps `value` alive beyond this scope. Only
    /// this environment's thread may read or delete it.
    pub(super) fn reference(&self, value: Value<'js>) -> Result<raw::Ref> {
        let mut reference = ptr::null_mut();
        // SAFETY: value belongs to this scope and the output slot is writable.
        check(unsafe {
            (raw::api().napi_create_reference)(self.raw, value.raw, 1, &mut reference)
        })?;
        Ok(reference)
    }

    /// The value of a strong reference.
    ///
    /// # Safety
    ///
    /// `reference` was created in this environment and not deleted yet.
    pub(super) unsafe fn reference_value(&self, reference: raw::Ref) -> Result<Value<'js>> {
        // SAFETY: the caller guarantees the reference is live in this environment.
        self.value(|out| unsafe {
            (raw::api().napi_get_reference_value)(self.raw, reference, out)
        })
    }

    /// Deletes a reference; its value may be collected afterwards.
    ///
    /// # Safety
    ///
    /// `reference` was created in this environment and is not used again.
    pub(super) unsafe fn delete_reference(&self, reference: raw::Ref) {
        // SAFETY: the caller guarantees a live reference that is not reused.
        let _ = unsafe { (raw::api().napi_delete_reference)(self.raw, reference) };
    }

    /// Calls `function` with `this` undefined. A thrown exception is
    /// cleared and reported as [`Error::Api`] with the pending status.
    pub(super) fn call<const N: usize>(
        &self,
        function: Value<'js>,
        args: [Value<'js>; N],
    ) -> Result<()> {
        let this = self.undefined()?;
        let args = args.map(Value::raw);
        let mut result = ptr::null_mut();
        // The function may run any JavaScript, which can detach buffers.
        self.invalidate_byte_views();
        // SAFETY: every handle belongs to this scope; argv holds N values.
        let status = unsafe {
            (raw::api().napi_call_function)(
                self.raw,
                this.raw,
                function.raw,
                N,
                args.as_ptr(),
                &mut result,
            )
        };
        if status == raw::PENDING_EXCEPTION {
            let mut exception = ptr::null_mut();
            // SAFETY: an exception is pending in this live scope.
            let _ = unsafe {
                (raw::api().napi_get_and_clear_last_exception)(self.raw, &mut exception)
            };
        }
        check(status)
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

fn check_byte_kind(kind: raw::TypedarrayType) -> Result<()> {
    if kind == raw::UINT8_ARRAY {
        Ok(())
    } else {
        Err(Error::Argument("expected a Uint8Array"))
    }
}

#[derive(Clone, Copy)]
pub(super) struct ByteView<'js> {
    value: Value<'js>,
    revision: u64,
    len: usize,
    data: *const u8,
    ordinary: bool,
}

impl ByteView<'_> {
    pub(super) fn len(self) -> usize {
        self.len
    }
}

/// Borrows the environment exclusively while any Rust slices are alive.
/// Only queries of the VM's backing storage are made in that period.
pub(super) struct Bytes<'env, 'js>(&'env mut Env<'js>);

impl<'env, 'js> Bytes<'env, 'js> {
    pub(super) fn view(&self, view: ByteView<'js>) -> Result<&'env [u8]> {
        let view = self.0.current_view(view)?;
        if view.len == 0 {
            return Ok(&[]);
        }
        if !view.ordinary {
            return Err(Error::Argument("expected an unshared byte view"));
        }
        // SAFETY: Node supplied a live, length-checked Uint8Array pointer.
        // Its plain buffer remains rooted and the borrowed environment prevents
        // JavaScript calls that could resize, detach or write it.
        Ok(unsafe { std::slice::from_raw_parts(view.data, view.len) })
    }
}

pub(super) struct Args<'js, const N: usize> {
    pub(super) this: Value<'js>,
    args: [raw::Value; N],
    len: usize,
    info: raw::CallbackInfo,
}

impl<'js, const N: usize> Args<'js, N> {
    pub(super) fn arg(&self, index: usize) -> Option<Value<'js>> {
        let value = *self.args.get(..self.len)?.get(index)?;
        // SAFETY: Node returned each non-null argument in this scope.
        (!value.is_null()).then(|| unsafe { Value::from_raw(value) })
    }

    pub(super) fn required(&self, index: usize) -> Result<Value<'js>> {
        self.arg(index)
            .ok_or(Error::Argument("missing a required argument"))
    }

    pub(super) fn construct(&self, env: &Env<'js>) -> Result<()> {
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
pub(super) unsafe fn scoped(
    raw_env: raw::Env,
    call: impl for<'js> FnOnce(&mut Env<'js>) -> Result<Value<'js>>,
) -> raw::Value {
    if raw_env.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller guarantees a live Node-API callback scope.
    let mut env = unsafe { Env::from_raw(raw_env) };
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

/// Enter with the environment and callback info supplied by Node-API.
pub(super) unsafe fn invoke<const N: usize>(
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

#[repr(transparent)]
pub(super) struct Field<'js>(
    raw::PropertyDescriptor,
    PhantomData<(&'js (), &'static CStr)>,
);

impl<'js> Field<'js> {
    pub(super) fn named(name: &'static CStr, value: Value<'js>) -> Self {
        let mut field = property(name, raw::DEFAULT_JSPROPERTY);
        field.value = value.raw;
        Self(field, PhantomData)
    }
}

pub(super) fn method(name: &'static CStr, callback: raw::Callback) -> raw::PropertyDescriptor {
    let mut descriptor = property(name, raw::DEFAULT_JSPROPERTY);
    descriptor.method = Some(callback);
    descriptor
}

pub(super) fn getter(name: &'static CStr, callback: raw::Callback) -> raw::PropertyDescriptor {
    let mut descriptor = property(name, raw::ENUMERABLE | raw::CONFIGURABLE);
    descriptor.getter = Some(callback);
    descriptor
}

pub(super) struct Class<T> {
    name: &'static CStr,
    tag: raw::TypeTag,
    kind: PhantomData<fn() -> T>,
}

impl<T: 'static> Class<T> {
    /// A tag is reserved for one Rust type across the entire addon.
    pub(super) const unsafe fn new(name: &'static CStr, lower: u64, upper: u64) -> Self {
        Self {
            name,
            tag: raw::TypeTag { lower, upper },
            kind: PhantomData,
        }
    }

    pub(super) fn define<'js>(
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

    pub(super) fn wrap<'js>(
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

    pub(super) fn unwrap<'js>(&'static self, env: &Env<'js>, object: Value<'js>) -> Result<Rc<T>> {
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
