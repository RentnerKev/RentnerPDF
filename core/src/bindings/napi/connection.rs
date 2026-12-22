//! What outlives a Node-API callback: the wake-ups that other threads send
//! to the JavaScript thread, and the promises and references that wait there.
//!
//! A [`Connection`] ties them to their environment. While it is open, its
//! environment is alive: a cleanup hook closes it before the environment
//! shuts down. Every use checks that, so nothing here reaches an environment
//! that is gone or another one.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::js::{Env, Error, Result, Value, check};
use super::raw;

/// Takes the wake-ups of a [`Signal`] on the JavaScript thread.
pub(super) trait Receiver: 'static {
    /// Called in a callback of its own after at least one wake-up.
    fn deliver(&self, env: &Env<'_>);

    /// The environment shuts down. No promise can settle any more.
    fn close(&self);
}

/// The thread-safe function of an open connection and its environment.
struct Open {
    function: raw::ThreadsafeFunction,
    env: raw::Env,
}

// SAFETY: Node-API permits calling and releasing a thread-safe function on
// every thread, and `Signal` does nothing else with it without an `Env`.
// Other threads never use the environment, only its address.
unsafe impl Send for Open {}

/// Wakes the JavaScript thread, from any thread. The slot holds the single
/// acquisition of the thread-safe function until it is given back.
#[derive(Clone, Default)]
pub(super) struct Signal(Arc<Mutex<Option<Open>>>);

impl Signal {
    fn lock(&self) -> MutexGuard<'_, Option<Open>> {
        // No JavaScript, user code or panic happens under this lock.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    /// Wakes the receiver. Returns false once the connection is closed.
    pub(super) fn wake(&self) -> bool {
        let mut slot = self.lock();
        let Some(open) = &*slot else {
            return false;
        };
        // SAFETY: The slot holds an acquisition, and the lock keeps it there
        // during the call. The wake-up has no data that somebody must free.
        let status = unsafe {
            (raw::api().napi_call_threadsafe_function)(
                open.function,
                ptr::null_mut(),
                raw::TSFN_NONBLOCKING,
            )
        };
        if status == raw::CLOSING {
            // This answer has given back the acquisition.
            *slot = None;
            return false;
        }
        true
    }

    fn release(&self, mode: raw::TsfnReleaseMode) {
        // Unlocked first: a host may finalize the function during the call.
        let open = self.lock().take();
        if let Some(open) = open {
            // SAFETY: Taking the slot gives up its acquisition, so this is the
            // last use of the function by this library.
            unsafe { (raw::api().napi_release_threadsafe_function)(open.function, mode) };
        }
    }

    /// Decides whether waiting for a wake-up keeps the process alive.
    pub(super) fn keep_alive(&self, env: &Env<'_>, keep: bool) -> Result<()> {
        let slot = self.lock();
        let open = open_in(&slot, env)?;
        let api = raw::api();
        let refer = if keep {
            api.napi_ref_threadsafe_function
        } else {
            api.napi_unref_threadsafe_function
        };
        // SAFETY: This is the thread of the function's environment, and the
        // lock keeps the acquisition in the slot during the call.
        check(unsafe { refer(env.raw(), open.function) })
    }

    fn check(&self, env: &Env<'_>) -> Result<()> {
        open_in(&self.lock(), env).map(|_| ())
    }
}

/// The function in `slot` if `env` is its environment. An open connection
/// has a live environment, so equal addresses mean the same one.
fn open_in<'a>(slot: &'a Option<Open>, env: &Env<'_>) -> Result<&'a Open> {
    let open = slot
        .as_ref()
        .ok_or(Error::Internal("the connection to JavaScript is closed"))?;
    if open.env == env.raw() {
        Ok(open)
    } else {
        // A host can load the addon twice in one thread. Bun lets the methods
        // of one copy run on the objects of the other.
        Err(Error::Argument(
            "the native object belongs to another environment",
        ))
    }
}

/// The JavaScript side of a [`Signal`], which is closed when the connection
/// is dropped. Promises and references keep their connection.
pub(super) struct Connection(Signal);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.release(raw::TSFN_RELEASE);
    }
}

/// What the callbacks of a thread-safe function work with. The function owns
/// it and gives it back to [`finalize`].
struct Context {
    signal: Signal,
    receiver: Rc<dyn Receiver>,
    /// Whether [`cleanup`] is registered with this context.
    hooked: Cell<bool>,
}

impl Connection {
    /// Opens a connection, which does not keep the process alive yet, with
    /// the receiver that `receiver` makes for its signal.
    pub(super) fn open<R: Receiver>(
        env: &Env<'_>,
        name: &str,
        receiver: impl FnOnce(Signal) -> Rc<R>,
    ) -> Result<(Rc<Self>, Rc<R>)> {
        let name = env.string(name)?;
        let signal = Signal::default();
        let receiver = receiver(signal.clone());
        let context = Box::into_raw(Box::new(Context {
            signal: signal.clone(),
            receiver: Rc::<R>::clone(&receiver),
            hooked: Cell::new(false),
        }));
        let api = raw::api();
        let mut function = ptr::null_mut();
        // SAFETY: The handles belong to this callback, and `deliver` stands in
        // for a JavaScript function. On success the function owns `context`.
        let status = unsafe {
            (api.napi_create_threadsafe_function)(
                env.raw(),
                ptr::null_mut(),
                ptr::null_mut(),
                name.raw(),
                0,
                1,
                context.cast(),
                Some(finalize),
                context.cast(),
                Some(deliver),
                &mut function,
            )
        };
        if let Err(error) = check(status) {
            // SAFETY: The call failed, so nothing else owns the box.
            drop(unsafe { Box::from_raw(context) });
            return Err(error);
        }
        *signal.lock() = Some(Open {
            function,
            env: env.raw(),
        });
        let connection = Rc::new(Self(signal));
        // SAFETY: Hooks run in reverse order, so this one closes the signal
        // before the host's own hook frees the function. The host finalizes
        // the function in a later callback, so `context` is still alive, and
        // `finalize` removes the hook before it frees the context.
        unsafe {
            check((api.napi_add_env_cleanup_hook)(
                env.raw(),
                Some(cleanup),
                context.cast(),
            ))?;
            (*context).hooked.set(true);
        }
        connection.0.keep_alive(env, false)?;
        Ok((connection, receiver))
    }

    /// A promise that the returned [`Deferred`] settles.
    pub(super) fn promise<'js>(self: &Rc<Self>, env: &Env<'js>) -> Result<(Deferred, Value<'js>)> {
        self.0.check(env)?;
        env.runs_js();
        let mut raw = ptr::null_mut();
        let mut promise = ptr::null_mut();
        // SAFETY: Both outputs are slots of their type, and the promise is a
        // handle of this callback.
        let promise = unsafe {
            check((raw::api().napi_create_promise)(
                env.raw(),
                &mut raw,
                &mut promise,
            ))?;
            Value::from_raw(promise)
        };
        let deferred = Deferred {
            raw,
            connection: Rc::clone(self),
        };
        Ok((deferred, promise))
    }

    /// A strong reference that keeps `value` alive beyond this callback.
    pub(super) fn reference<'js>(
        self: &Rc<Self>,
        env: &Env<'js>,
        value: Value<'js>,
    ) -> Result<Reference> {
        self.0.check(env)?;
        Ok(Reference {
            raw: env.strong_reference(value)?,
            connection: Rc::clone(self),
        })
    }
}

unsafe extern "C" fn deliver(env: raw::Env, _: raw::Value, context: *mut c_void, _: *mut c_void) {
    if env.is_null() {
        return;
    }
    // SAFETY: The function owns its context until `finalize`. A non-null
    // environment is the one of this callback on its JavaScript thread. The
    // receiver is cloned because it may end the connection.
    unsafe {
        let receiver = Rc::clone(&(*context.cast::<Context>()).receiver);
        receiver.deliver(&Env::from_raw(env));
    }
}

unsafe extern "C" fn cleanup(context: *mut c_void) {
    // SAFETY: `finalize` removes this hook before it frees the context.
    let context = unsafe { &*context.cast::<Context>() };
    context.hooked.set(false);
    let signal = context.signal.clone();
    let receiver = Rc::clone(&context.receiver);
    // The environment is still alive. Its host finalizes the function, and
    // with it the context, after this release.
    signal.release(raw::TSFN_ABORT);
    receiver.close();
}

unsafe extern "C" fn finalize(env: raw::Env, context: *mut c_void, _: *mut c_void) {
    // SAFETY: The function gives back the box it owned in its last callback.
    let owned = unsafe { Box::from_raw(context.cast::<Context>()) };
    // The function is gone, whoever still has the signal.
    *owned.signal.lock() = None;
    if owned.hooked.get() {
        // SAFETY: `open` registered this pair of arguments, once, and the hook
        // has not run.
        let removed = !env.is_null()
            && unsafe { (raw::api().napi_remove_env_cleanup_hook)(env, Some(cleanup), context) }
                == raw::OK;
        if !removed {
            // The hook will still use the context.
            std::mem::forget(owned);
        }
    }
}

/// Settles one promise.
pub(super) struct Deferred {
    raw: raw::Deferred,
    connection: Rc<Connection>,
}

impl Deferred {
    /// Resolves the promise with a value or rejects it with an error. A
    /// failed call cannot be repeated: Node-API may have used the promise up.
    pub(super) fn settle<'js>(
        self,
        env: &Env<'js>,
        result: std::result::Result<Value<'js>, Value<'js>>,
    ) -> Result<()> {
        self.connection.0.check(env)?;
        env.runs_js();
        let api = raw::api();
        let (conclude, value) = match result {
            Ok(value) => (api.napi_resolve_deferred, value),
            Err(error) => (api.napi_reject_deferred, error),
        };
        // SAFETY: `check` shows that the promise is one of this environment.
        // `self` is consumed, so nothing settles it again.
        check(unsafe { conclude(env.raw(), self.raw, value.raw()) })
    }
}

/// Keeps a JavaScript value alive.
pub(super) struct Reference {
    raw: raw::Ref,
    connection: Rc<Connection>,
}

impl Reference {
    pub(super) fn value<'js>(&self, env: &Env<'js>) -> Result<Value<'js>> {
        self.connection.0.check(env)?;
        let mut value = ptr::null_mut();
        // SAFETY: `check` shows that the reference is one of this environment,
        // and only `drop` deletes it. A strong one always has a value.
        unsafe {
            check((raw::api().napi_get_reference_value)(
                env.raw(),
                self.raw,
                &mut value,
            ))?;
            Ok(Value::from_raw(value))
        }
    }
}

impl Drop for Reference {
    fn drop(&mut self) {
        if let Some(open) = &*self.connection.0.lock() {
            // SAFETY: The environment is alive while its connection is open,
            // and `Rc` keeps this value on its thread. Nothing uses the
            // reference after its drop.
            unsafe { (raw::api().napi_delete_reference)(open.env, self.raw) };
        }
    }
}
