//! One connection per engine delivers owned results in batches, and the
//! latest progress of each render before them. Promises and progress
//! callbacks stay on the JavaScript thread that created them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::connection::{Connection, Deferred, Receiver, Reference, Signal};
use super::js::{Env, Error, Result, Value};
use super::progress::{Spacing, Throttle};
use super::{EngineResult, invoice_result, js_error, render_result};
use crate::buffers::Buffers;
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
    deferred: Deferred,
    /// The render's progress callback, referenced until the render settles.
    progress: Option<Reference>,
    /// When the callback got which stage last.
    spacing: Spacing,
}

/// Calls a render's progress callback with the stage's number, the page and
/// the page count (-1 when unknown) and the fraction. A callback that
/// throws does not affect the render.
fn report_progress<'js>(env: &Env<'js>, callback: Value<'js>, progress: &RenderProgress) {
    let count = |value: Option<usize>| value.map_or(-1.0, |value| value as f64);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        env.call(
            callback,
            &[
                env.number(f64::from(progress.stage.index()))?,
                env.number(count(progress.page))?,
                env.number(count(progress.pages))?,
                env.number(progress.fraction)?,
            ],
        )
    }));
}

/// What the promise of `rendered` settles with: a value or a rejection. The
/// value has a copy of the PDF, so its buffer returns to the engine.
fn conclusion<'js>(
    env: &Env<'js>,
    rendered: Rendered,
    buffers: &Buffers,
) -> Result<std::result::Result<Value<'js>, Value<'js>>> {
    match rendered {
        Ok(Output::Pdf(pdf)) => {
            let copy = env.buffer_copy(&pdf);
            buffers.give(pdf);
            copy.map(Ok)
        }
        Ok(Output::Detailed(output)) => {
            let result = render_result(env, &output);
            buffers.give(output.pdf);
            result.map(Ok)
        }
        Ok(Output::Invoice(file)) => invoice_result(env, file).map(Ok),
        Ok(Output::Json(json)) => env.string(&json).map(Ok),
        Err(error) => js_error(env, &error).map(Err),
    }
}

impl Resolver {
    fn settle(self, env: &Env<'_>, rendered: Rendered, buffers: &Buffers) {
        let Self {
            deferred, progress, ..
        } = self;
        drop(progress);
        let conclusion = catch_unwind(AssertUnwindSafe(|| conclusion(env, rendered, buffers)))
            .unwrap_or_else(|_| Err(Error::internal("could not convert the render result")))
            .or_else(|error| error.into_value(env).map(Err))
            .or_else(|_| env.clear_exception().map(Err));
        if let Ok(conclusion) = conclusion
            && deferred.settle(env, conclusion).is_err()
        {
            // An undeliverable exception must not block other jobs in this batch.
            let _ = env.clear_exception();
        }
    }
}

const BATCH_SIZE: usize = 32;

/// What waits for the next delivery.
#[derive(Default)]
struct Waiting {
    ready: VecDeque<(u64, Rendered)>,
    /// The latest progress of each render that reported since the last
    /// delivery; a delivery takes all of them.
    progress: Vec<(u64, RenderProgress)>,
}

struct Queue {
    signal: Signal,
    waiting: Mutex<Waiting>,
}

impl Queue {
    /// Adds to what waits, and wakes the JavaScript thread if `add` returns
    /// true. Nothing waits once the connection is closed.
    fn push(&self, add: impl FnOnce(&mut Waiting) -> bool) {
        let mut waiting = lock(&self.waiting);
        if self.signal.is_open() && add(&mut waiting) && !self.signal.wake() {
            *waiting = Waiting::default();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Queue bookkeeping and nonblocking wake-ups run under this lock. No
    // render, JavaScript execution or value conversion holds it.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct Ticket {
    id: Option<u64>,
    queue: Arc<Queue>,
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
            queue.push(|waiting| {
                let mut reports = waiting.progress.iter_mut();
                if let Some(report) = reports.find(|(render, _)| *render == id) {
                    // A wake-up is pending since the list became non-empty.
                    report.1 = *progress;
                    return false;
                }
                waiting.progress.push((id, *progress));
                waiting.progress.len() == 1
            });
        }))
    }

    pub(super) fn complete(mut self, rendered: Rendered) {
        if let Some(id) = self.id.take() {
            self.enqueue(id, rendered);
        }
    }

    fn enqueue(&self, id: u64, rendered: Rendered) {
        self.queue.push(|waiting| {
            let notify = waiting.ready.len().is_multiple_of(BATCH_SIZE);
            waiting.ready.push_back((id, rendered));
            notify
        });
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
    queue: Arc<Queue>,
    /// The engine's store of buffers. The engine itself may be closed.
    buffers: Arc<Buffers>,
}

impl Receiver for Local {
    fn deliver(&self, env: &Env<'_>) {
        let (batch, progress) = {
            let mut waiting = lock(&self.queue.waiting);
            let count = waiting.ready.len().min(BATCH_SIZE);
            let batch = waiting.ready.drain(..count).collect::<Vec<_>>();
            (batch, std::mem::take(&mut waiting.progress))
        };
        // A render queues its last progress before its result, so the callback
        // sees it before the promise settles.
        for (id, report) in progress {
            // Release the borrow before the callback, which may reenter JS.
            let callback = self.pending.borrow_mut().get_mut(&id).and_then(|resolver| {
                let reference = resolver.progress.as_ref()?;
                resolver
                    .spacing
                    .admit(&report, Instant::now())
                    .then(|| reference.value(env).ok())?
            });
            if let Some(callback) = callback {
                report_progress(env, callback, &report);
            }
        }
        for (id, rendered) in batch {
            // Release the borrow before conversion/settlement, which may reenter JS.
            let resolver = self.pending.borrow_mut().remove(&id);
            if let Some(resolver) = resolver {
                resolver.settle(env, rendered, &self.buffers);
            }
        }
        if self.pending.borrow().is_empty() {
            let _ = self.queue.signal.keep_alive(env, false);
        }
    }

    fn close(&self) {
        *lock(&self.queue.waiting) = Waiting::default();
        // Promises can only be settled while JavaScript can run.
        drop(self.pending.take());
    }
}

/// The renders of one engine. Its connection closes with the last of them.
pub(super) struct Completions {
    local: Rc<Local>,
    connection: Rc<Connection>,
}

impl Completions {
    pub(super) fn new(env: &Env<'_>, buffers: Arc<Buffers>) -> Result<Self> {
        let (connection, local) = Connection::open(env, "rentnerPdfCompletion", |signal| {
            Rc::new(Local {
                pending: RefCell::default(),
                next_id: Cell::new(0),
                queue: Arc::new(Queue {
                    signal,
                    waiting: Mutex::default(),
                }),
                buffers,
            })
        })?;
        Ok(Self { local, connection })
    }

    /// A promise for a new render and the ticket that settles it. The
    /// render's `progress` callback is referenced until then.
    pub(super) fn register<'env>(
        &self,
        env: &Env<'env>,
        progress: Option<Value<'env>>,
    ) -> Result<(Ticket, Value<'env>)> {
        let Local {
            pending,
            next_id,
            queue,
            ..
        } = &*self.local;
        let id = next_id.get();
        let next = id
            .checked_add(1)
            .ok_or_else(|| Error::internal("render id exhausted"))?;
        next_id.set(next);
        let progress = progress
            .map(|callback| self.connection.reference(env, callback))
            .transpose()?;
        let reports_progress = progress.is_some();
        let idle = pending.borrow().is_empty();
        if idle {
            queue.signal.keep_alive(env, true)?;
        }
        let (deferred, promise) = self.connection.promise(env).inspect_err(|_| {
            if idle {
                let _ = queue.signal.keep_alive(env, false);
            }
        })?;
        pending.borrow_mut().insert(
            id,
            Resolver {
                deferred,
                progress,
                spacing: Spacing::default(),
            },
        );
        let ticket = Ticket {
            id: Some(id),
            queue: Arc::clone(queue),
            reports_progress,
        };
        Ok((ticket, promise))
    }
}
