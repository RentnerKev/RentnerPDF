//! One thread-safe function per engine delivers owned results in batches,
//! and the latest progress of each render before them. Native deferreds and
//! progress callbacks stay on the JavaScript thread that created them.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use super::js::{Env, Error, Result, Value, check};
use super::progress::{Spacing, Throttle};
use super::{EngineResult, invoice_result, js_error, raw, render_result};
use crate::{ProgressSink, RenderProgress};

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
    Invoice(Option<crate::InvoiceFile>),
    Json(String),
}

type Rendered = EngineResult<Output>;

struct Resolver {
    deferred: raw::Deferred,
    /// The render's progress callback, referenced until the render settles.
    progress: Option<raw::Ref>,
    /// When the callback got which stage last.
    spacing: Spacing,
    _notifier: Rc<Notifier>,
}

/// Calls a render's progress callback with the stage's number, the page and
/// the page count (-1 when unknown) and the fraction. A callback that
/// throws does not affect the render.
fn report_progress(env: &Env<'_>, reference: raw::Ref, progress: &RenderProgress) {
    let count = |value: Option<usize>| value.map_or(-1.0, |value| value as f64);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the reference lives until its resolver settles, which
        // happens on this thread after the reports of a delivery.
        let callback = unsafe { env.reference_value(reference) }?;
        env.call(
            callback,
            [
                env.number(f64::from(progress.stage.index()))?,
                env.number(count(progress.page))?,
                env.number(count(progress.pages))?,
                env.number(progress.fraction)?,
            ],
        )
    }));
}

impl Resolver {
    fn settle(self, env: &Env<'_>, rendered: Rendered) {
        if let Some(reference) = self.progress {
            // SAFETY: the resolver was removed from the pending map, so
            // nothing reads its reference again.
            unsafe { env.delete_reference(reference) };
        }
        let output = catch_unwind(AssertUnwindSafe(|| match rendered {
            Ok(Output::Pdf(pdf)) => env.buffer(pdf).map(|value| (value, true)),
            Ok(Output::Detailed(output)) => render_result(env, output).map(|value| (value, true)),
            Ok(Output::Invoice(file)) => invoice_result(env, file).map(|value| (value, true)),
            Ok(Output::Json(json)) => env.string(&json).map(|value| (value, true)),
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
    /// The latest progress of each render that reported since the last
    /// delivery; a delivery takes all of them.
    progress: Vec<(u64, RenderProgress)>,
}

impl Queue {
    /// Wakes the JavaScript thread. Returns false once the thread-safe
    /// function is closing, which also drops everything queued.
    fn wake(&mut self) -> bool {
        let Some(Signal(handle)) = self.signal else {
            return false;
        };
        // SAFETY: the lock protects the shared TSFN acquisition. Each wakeup
        // has null data, so it needs no disposal if JS is no longer callable.
        let status = unsafe {
            (raw::api().napi_call_threadsafe_function)(handle, null_mut(), raw::TSFN_NONBLOCKING)
        };
        if status == raw::CLOSING {
            // A closing return consumes the acquisition, so there is no release.
            self.signal = None;
            self.ready.clear();
            self.progress.clear();
            return false;
        }
        true
    }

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
    /// Whether the render was given a progress callback.
    reports_progress: bool,
}

impl Ticket {
    /// The sink of a render with a progress callback: it queues the
    /// reports the [`Throttle`] admits, the latest one per render.
    pub(super) fn progress_sink(&self) -> Option<ProgressSink> {
        let id = self.id.filter(|_| self.reports_progress)?;
        let queue = Arc::clone(&self.queue);
        let throttle = Mutex::new(Throttle::default());
        Some(ProgressSink::new(move |progress| {
            if !lock(&throttle).admit(progress, Instant::now()) {
                return;
            }
            let mut queue = lock(&queue);
            if queue.signal.is_none() {
                return;
            }
            if let Some(entry) = queue.progress.iter_mut().find(|(render, _)| *render == id) {
                // A wakeup is pending since the list became non-empty.
                entry.1 = *progress;
                return;
            }
            let wake = queue.progress.is_empty();
            queue.progress.push((id, *progress));
            if wake {
                queue.wake();
            }
        }))
    }

    pub(super) fn complete(mut self, rendered: Rendered) {
        if let Some(id) = self.id.take() {
            self.enqueue(id, rendered);
        }
    }

    fn enqueue(&self, id: u64, rendered: Rendered) {
        let mut queue = lock(&self.queue);
        if queue.signal.is_none() {
            return;
        }
        let notify = queue.ready.len().is_multiple_of(BATCH_SIZE);
        queue.ready.push_back((id, rendered));
        if notify {
            queue.wake();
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
    let (batch, progress) = {
        let mut queue = lock(&local.queue);
        let count = queue.ready.len().min(BATCH_SIZE);
        let batch = queue.ready.drain(..count).collect::<Vec<_>>();
        (batch, std::mem::take(&mut queue.progress))
    };
    // A render queues its last progress before its result, so the callback
    // sees it before the promise settles.
    for (id, report) in progress {
        // Release the borrow before the callback, which may reenter JS.
        let callback = local
            .pending
            .borrow_mut()
            .get_mut(&id)
            .and_then(|resolver| {
                let reference = resolver.progress?;
                resolver
                    .spacing
                    .admit(&report, Instant::now())
                    .then_some(reference)
            });
        if let Some(reference) = callback {
            report_progress(&env, reference, &report);
        }
    }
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
    queue.progress.clear();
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

    /// A promise for a new render and the ticket that settles it. The
    /// render's `progress` callback is referenced until then.
    pub(super) fn register<'env>(
        &self,
        env: &Env<'env>,
        progress: Option<Value<'env>>,
    ) -> Result<(Ticket, Value<'env>)> {
        let id = self.local.next_id.get();
        let next = id
            .checked_add(1)
            .ok_or_else(|| Error::internal("render id exhausted"))?;
        self.local.next_id.set(next);
        let reference = progress
            .map(|callback| env.reference(callback))
            .transpose()?;
        let release = |error| {
            if let Some(reference) = reference {
                // SAFETY: the reference was never stored.
                unsafe { env.delete_reference(reference) };
            }
            error
        };
        if self.local.pending.borrow().is_empty() {
            lock(&self.local.queue)
                .keep_alive(env, true)
                .map_err(release)?;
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
            return Err(release(error));
        }
        self.local.pending.borrow_mut().insert(
            id,
            Resolver {
                deferred,
                progress: reference,
                spacing: Spacing::default(),
                _notifier: Rc::clone(&self.notifier),
            },
        );
        // SAFETY: Node-API created the promise in this environment's active scope.
        let promise = unsafe { Value::from_raw(promise) };
        Ok((
            Ticket {
                id: Some(id),
                queue: Arc::clone(&self.local.queue),
                reports_progress: reference.is_some(),
            },
            promise,
        ))
    }
}
