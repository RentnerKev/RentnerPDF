//! One thread-safe function per engine delivers owned results in batches.
//! Native deferreds stay on the JavaScript thread that created them.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use super::js::{Env, Error, Result, Value, check};
use super::{EngineResult, js_error, raw, render_result};

pub(super) enum OutputKind {
    Pdf,
    Detailed,
    #[cfg(feature = "live-preview")]
    /// The draw list or PDF for a preview request.
    Preview(String),
}

pub(super) enum Output {
    Pdf(Vec<u8>),
    Detailed(crate::RenderOutput),
}

type Rendered = EngineResult<Output>;

struct Resolver {
    deferred: raw::Deferred,
    _notifier: Rc<Notifier>,
}

impl Resolver {
    fn settle(self, env: &Env<'_>, rendered: Rendered) {
        let output = catch_unwind(AssertUnwindSafe(|| match rendered {
            Ok(Output::Pdf(pdf)) => env.buffer(pdf).map(|value| (value, true)),
            Ok(Output::Detailed(output)) => render_result(env, output).map(|value| (value, true)),
            Err(error) => js_error(env, &error).map(|value| (value, false)),
        }))
        .unwrap_or_else(|_| Err(Error::internal("could not convert the render result")));
        let value = match output {
            Ok(value) => Ok(value),
            Err(error) => error.into_value(env).map(|value| (value, false)),
        };
        let api = raw::api();
        let value = value.or_else(|_| {
            let mut exception = null_mut();
            // SAFETY: the live callback scope accepts an exception output slot.
            check(unsafe { (api.napi_get_and_clear_last_exception)(env.raw(), &mut exception) })?;
            // SAFETY: the successful call supplied the exception or undefined.
            Ok::<_, Error>((unsafe { Value::from_raw(exception) }, false))
        });
        if let Ok((value, resolve)) = value {
            let finish = if resolve {
                api.napi_resolve_deferred
            } else {
                api.napi_reject_deferred
            };
            // SAFETY: this resolver was removed from the originating environment's
            // pending map. Settlement consumes it, so even on failure we cannot retry.
            let status = unsafe { finish(env.raw(), self.deferred, value.raw()) };
            if status != raw::OK {
                // An undeliverable exception must not block other jobs in this batch.
                let mut exception = null_mut();
                // SAFETY: the live callback scope accepts an exception output slot.
                unsafe { (api.napi_get_and_clear_last_exception)(env.raw(), &mut exception) };
            }
        }
    }
}

const BATCH_SIZE: usize = 32;

struct Signal(raw::ThreadsafeFunction);

// SAFETY: Node-API permits using the TSFN handle from native threads. Queue's
// mutex serializes access to its single native acquisition, including release.
// Calls requiring an environment are made exclusively on the JavaScript thread.
unsafe impl Send for Signal {}

#[derive(Default)]
struct Queue {
    signal: Option<Signal>,
    ready: VecDeque<(u64, Rendered)>,
}

impl Queue {
    fn release_signal(&mut self, abort: bool) {
        if let Some(Signal(handle)) = self.signal.take() {
            let mode = if abort {
                raw::TSFN_ABORT
            } else {
                raw::TSFN_RELEASE
            };
            // SAFETY: taking the handle consumes our initial acquisition. The
            // queue mutex excludes all other calls and future calls see None.
            unsafe { (raw::api().napi_release_threadsafe_function)(handle, mode) };
        }
    }

    fn keep_alive(&self, env: &Env<'_>, refer: bool) -> Result<()> {
        let Some(Signal(handle)) = self.signal else {
            return Err(Error::internal("render completion queue is closed"));
        };
        let api = raw::api();
        let set_ref = if refer {
            api.napi_ref_threadsafe_function
        } else {
            api.napi_unref_threadsafe_function
        };
        // SAFETY: callers are on the originating JavaScript thread and hold the
        // queue lock, which prevents releasing the handle during this call.
        check(unsafe { set_ref(env.raw(), handle) })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Queue bookkeeping and nonblocking TSFN operations run under this lock.
    // No render, JavaScript execution or value conversion holds it.
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Notifier(Arc<Mutex<Queue>>);

impl Drop for Notifier {
    fn drop(&mut self) {
        // The engine and all its deferreds have finished using the signal.
        lock(&self.0).release_signal(false);
    }
}

pub(super) struct Ticket {
    id: Option<u64>,
    queue: Arc<Mutex<Queue>>,
}

impl Ticket {
    pub(super) fn complete(mut self, rendered: Rendered) {
        if let Some(id) = self.id.take() {
            self.enqueue(id, rendered);
        }
    }

    fn enqueue(&self, id: u64, rendered: Rendered) {
        let mut queue = lock(&self.queue);
        let Some(Signal(handle)) = queue.signal else {
            return;
        };
        let notify = queue.ready.len().is_multiple_of(BATCH_SIZE);
        queue.ready.push_back((id, rendered));
        if notify {
            // SAFETY: the lock protects the shared TSFN acquisition. Each wakeup
            // has null data, so it needs no disposal if JS is no longer callable.
            let status = unsafe {
                (raw::api().napi_call_threadsafe_function)(
                    handle,
                    null_mut(),
                    raw::TSFN_NONBLOCKING,
                )
            };
            if status == raw::CLOSING {
                // A closing return consumes the acquisition, so there is no release.
                queue.signal = None;
                queue.ready.clear();
            }
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.enqueue(
                id,
                Err(crate::Error::new(
                    crate::ErrorCode::Internal,
                    "render job ended before reporting its result",
                )),
            );
        }
    }
}

struct Local {
    pending: RefCell<HashMap<u64, Resolver>>,
    next_id: Cell<u64>,
    cleanup_hook: Cell<bool>,
    queue: Arc<Mutex<Queue>>,
}

pub(super) struct Completions {
    local: Rc<Local>,
    notifier: Rc<Notifier>,
}

unsafe extern "C" fn deliver(env: raw::Env, _: raw::Value, context: *mut c_void, _: *mut c_void) {
    if env.is_null() {
        return;
    }
    // SAFETY: the TSFN owns an Rc<Local> at callback entry. Keep another
    // reference while delivery may release the last notifier. A non-null env
    // denotes an active callback scope on the owning JavaScript thread.
    let (local, env) = unsafe {
        let context = context.cast::<Local>();
        Rc::increment_strong_count(context);
        (Rc::from_raw(context), Env::from_raw(env))
    };
    let batch = {
        let mut queue = lock(&local.queue);
        let count = queue.ready.len().min(BATCH_SIZE);
        queue.ready.drain(..count).collect::<Vec<_>>()
    };
    for (id, rendered) in batch {
        // Release the borrow before conversion/settlement, which may reenter JS.
        let resolver = local.pending.borrow_mut().remove(&id);
        if let Some(resolver) = resolver {
            resolver.settle(&env, rendered);
        }
    }
    if local.pending.borrow().is_empty() {
        let _ = lock(&local.queue).keep_alive(&env, false);
    }
}

unsafe extern "C" fn cleanup(context: *mut c_void) {
    // SAFETY: the registered cleanup hook owns exactly one Rc strong count.
    let local = unsafe { Rc::from_raw(context.cast::<Local>()) };
    local.cleanup_hook.set(false);
    let mut queue = lock(&local.queue);
    // The host runs cleanup on the owning thread before tearing down the env.
    // Serialize the last release with workers that may still be rendering.
    queue.release_signal(true);
    queue.ready.clear();
    drop(queue);
    // Deferreds can only be settled with a live JS callback scope.
    local.pending.borrow_mut().clear();
}

unsafe extern "C" fn finalize(env: raw::Env, context: *mut c_void, _: *mut c_void) {
    // SAFETY: finalization consumes the TSFN's Rc on its originating thread.
    let local = unsafe { Rc::from_raw(context.cast::<Local>()) };
    if local.cleanup_hook.get() && !env.is_null() {
        // SAFETY: this environment and context are the pair passed at registration.
        let status =
            unsafe { (raw::api().napi_remove_env_cleanup_hook)(env, Some(cleanup), context) };
        if status == raw::OK {
            local.cleanup_hook.set(false);
            // SAFETY: removal transfers back the Rc count that belonged to the hook.
            unsafe { drop(Rc::from_raw(context.cast::<Local>())) };
        }
    }
}

impl Completions {
    pub(super) fn new(env: &Env<'_>) -> Result<Self> {
        let name = env.string("rentnerPdfCompletion")?;
        let queue = Arc::new(Mutex::new(Queue::default()));
        let local = Rc::new(Local {
            pending: RefCell::default(),
            next_id: Cell::new(0),
            cleanup_hook: Cell::new(false),
            queue: Arc::clone(&queue),
        });
        let notifier = Rc::new(Notifier(queue));
        let context = Rc::into_raw(Rc::clone(&local)).cast_mut().cast();
        let mut handle = null_mut();
        let api = raw::api();
        // SAFETY: a custom call callback allows a null JS function. A successful
        // call transfers one Rc count to the TSFN's finalizer on this thread.
        let status = unsafe {
            (api.napi_create_threadsafe_function)(
                env.raw(),
                null_mut(),
                null_mut(),
                name.raw(),
                0,
                1,
                context,
                Some(finalize),
                context,
                Some(deliver),
                &mut handle,
            )
        };
        if let Err(error) = check(status) {
            // SAFETY: failed creation did not transfer ownership to the runtime.
            unsafe { drop(Rc::from_raw(context.cast::<Local>())) };
            return Err(error);
        }
        lock(&local.queue).signal = Some(Signal(handle));
        let hook_context = Rc::into_raw(Rc::clone(&local)).cast_mut().cast();
        // SAFETY: register after TSFN creation so cleanup runs before the host's
        // TSFN cleanup. A successful registration owns the extra Rc count.
        let status =
            unsafe { (api.napi_add_env_cleanup_hook)(env.raw(), Some(cleanup), hook_context) };
        if let Err(error) = check(status) {
            // SAFETY: failed registration did not take ownership of the hook count.
            unsafe { drop(Rc::from_raw(hook_context.cast::<Local>())) };
            return Err(error);
        }
        local.cleanup_hook.set(true);
        lock(&local.queue).keep_alive(env, false)?;
        Ok(Self { local, notifier })
    }

    pub(super) fn register<'env>(&self, env: &Env<'env>) -> Result<(Ticket, Value<'env>)> {
        let id = self.local.next_id.get();
        let next = id
            .checked_add(1)
            .ok_or_else(|| Error::internal("render id exhausted"))?;
        self.local.next_id.set(next);
        if self.local.pending.borrow().is_empty() {
            lock(&self.local.queue).keep_alive(env, true)?;
        }
        let mut deferred = null_mut();
        let mut promise = null_mut();
        // SAFETY: this is the owning JS thread and both outputs are writable.
        let status =
            unsafe { (raw::api().napi_create_promise)(env.raw(), &mut deferred, &mut promise) };
        if let Err(error) = check(status) {
            if self.local.pending.borrow().is_empty() {
                let _ = lock(&self.local.queue).keep_alive(env, false);
            }
            return Err(error);
        }
        self.local.pending.borrow_mut().insert(
            id,
            Resolver {
                deferred,
                _notifier: Rc::clone(&self.notifier),
            },
        );
        // SAFETY: Node-API created the promise in this environment's active scope.
        let promise = unsafe { Value::from_raw(promise) };
        Ok((
            Ticket {
                id: Some(id),
                queue: Arc::clone(&self.local.queue),
            },
            promise,
        ))
    }
}
