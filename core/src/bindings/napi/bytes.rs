//! The bytes of `Uint8Array`s. JavaScript owns their storage and can resize,
//! detach or share it. A view is therefore inspected again after every call
//! that can run JavaScript, and Rust borrows its bytes only while no such
//! call is possible. Nothing here can stop other native code from writing to
//! a buffer meanwhile; the application must not pass one that is in use.

use std::ffi::c_void;
use std::ptr;

use super::js::{Env, Error, Result, Value, check};
use super::raw;

/// The storage of a `Uint8Array` at one revision of its environment.
#[derive(Clone, Copy)]
pub(super) struct ByteView<'js> {
    value: Value<'js>,
    revision: u64,
    len: usize,
    data: *const u8,
    /// Whether an `ArrayBuffer` holds the bytes. Other threads can write to
    /// any other buffer.
    ordinary: bool,
}

impl ByteView<'_> {
    pub(super) fn len(self) -> usize {
        self.len
    }
}

/// What Node-API reports about a typed array.
struct TypedArray<'js> {
    kind: raw::TypedarrayType,
    len: usize,
    data: *mut c_void,
    backing: Option<Value<'js>>,
}

impl TypedArray<'_> {
    fn check_kind(&self) -> Result<()> {
        if self.kind == raw::UINT8_ARRAY {
            Ok(())
        } else {
            Err(Error::Argument("expected a Uint8Array"))
        }
    }
}

impl<'js> Env<'js> {
    fn typed_array(&self, value: Value<'js>) -> Result<TypedArray<'js>> {
        let mut kind = -1;
        let mut len = 0;
        let mut data = ptr::null_mut();
        let mut backing = ptr::null_mut();
        // SAFETY: The handle belongs to this callback, and so does the buffer
        // that a successful call returns. Every output is a slot of its type.
        let backing = unsafe {
            check((raw::api().napi_get_typedarray_info)(
                self.raw(),
                value.raw(),
                &mut kind,
                &mut len,
                &mut data,
                &mut backing,
                ptr::null_mut(),
            ))?;
            (!backing.is_null()).then(|| Value::from_raw(backing))
        };
        Ok(TypedArray {
            kind,
            len,
            data,
            backing,
        })
    }

    /// Validates an argument before another argument's getter can run. The
    /// storage only counts once the getters have finished.
    pub(super) fn require_byte_kind(&self, value: Value<'js>) -> Result<()> {
        self.typed_array(value)?.check_kind()
    }

    pub(super) fn inspect_bytes(&self, value: Value<'js>) -> Result<ByteView<'js>> {
        let array = self.typed_array(value)?;
        array.check_kind()?;
        let TypedArray { len, data, .. } = array;
        if len > isize::MAX as usize || (len != 0 && data.is_null()) {
            return Err(Error::Argument("invalid Uint8Array storage"));
        }
        let ordinary = len == 0
            || match array.backing {
                Some(backing) => self.is_arraybuffer(backing)?,
                None => return Err(Error::Argument("missing Uint8Array backing buffer")),
            };
        Ok(ByteView {
            value,
            revision: self.revision(),
            len,
            data: data.cast(),
            ordinary,
        })
    }

    fn current_view(&self, view: ByteView<'js>) -> Result<ByteView<'js>> {
        if view.revision == self.revision() {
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
        let constructor = self.get(self.global()?, c"Uint8Array")?;
        let copy = self.construct(constructor, &[view.value])?;
        let copied = self.inspect_bytes(copy)?;
        if copied.len != view.len || !copied.ordinary {
            return Err(Error::Argument("could not copy a shared Uint8Array"));
        }
        Ok(copied)
    }

    pub(super) fn bytes(&mut self) -> Bytes<'_, 'js> {
        Bytes(self)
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
        // SAFETY: The view was inspected after the last call that could run
        // JavaScript, so its pointer and checked length are current. The array
        // is a handle of this callback and keeps its plain buffer alive. The
        // exclusive borrow of the environment lasts as long as the slice, so
        // no JavaScript can resize, detach or write the buffer meanwhile.
        // One assumption remains, as for every addon that borrows a buffer:
        // no other native code writes to it from another thread, such as a
        // pending `fs.read`. Node-API cannot tell, so the security model asks
        // the application for it.
        Ok(unsafe { std::slice::from_raw_parts(view.data, view.len) })
    }
}
