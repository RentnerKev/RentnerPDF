//! Async renders share one event-loop handle. Workers enqueue owned results;
//! promise creation and settlement run on the environment's JavaScript thread.

#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use napi::bindgen_prelude::{Buffer, Either, Function, FunctionRef, JsObjectValue, Object};
use napi::threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode};
use napi::{Env, Error, Result, Status, sys};

use super::{EngineResult, NativeRenderResult, js_error, render_result};

pub(super) enum OutputKind {
    Pdf,
    Detailed,
}

type Rendered = EngineResult<rentnerpdf::RenderOutput>;
type Signal = ThreadsafeFunction<(), (), (), Status, false, true>;
type Value = Either<Buffer, NativeRenderResult>;

struct Resolver {
    kind: OutputKind,
    resolve: FunctionRef<Value, ()>,
    reject: FunctionRef<Error, ()>,
}

impl Resolver {
    fn settle(self, env: &Env, rendered: Rendered) -> Result<()> {
        let result = rendered
            .map_err(|error| js_error(env, &error))
            .and_then(|output| {
                let value = match self.kind {
                    OutputKind::Pdf => Either::A(Buffer::from(output.pdf)),
                    OutputKind::Detailed => Either::B(render_result(output)),
                };
                self.resolve.borrow_back(env)?.call(value)
            });
        if let Err(error) = result {
            self.reject.borrow_back(env)?.call(error)?;
        }
        Ok(())
    }
}

const BATCH_SIZE: usize = 32;
type Ready = Arc<Mutex<VecDeque<(u64, Rendered)>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // These locks protect only standard collection operations and the N-API
    // handle. No application callback or render runs with either lock held.
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) struct Ticket {
    id: u64,
    ready: Ready,
    signal: Arc<Mutex<Signal>>,
}

impl Ticket {
    pub(super) fn complete(self, rendered: Rendered) {
        let notify = {
            let mut ready = lock(&self.ready);
            let notify = ready.len().is_multiple_of(BATCH_SIZE);
            ready.push_back((self.id, rendered));
            notify
        };
        if notify {
            // Reserve one wakeup for each batch, including a partial final
            // batch. The unbounded TSFN only refuses calls during shutdown.
            if lock(&self.signal).call((), ThreadsafeFunctionCallMode::NonBlocking) != Status::Ok {
                lock(&self.ready).clear();
            }
        }
    }
}

type Pending = Rc<RefCell<HashMap<u64, Resolver>>>;

pub(super) struct Completions {
    factory: FunctionRef<(), Object<'static>>,
    pending: Pending,
    next_id: Cell<u64>,
    ready: Ready,
    signal: Arc<Mutex<Signal>>,
}

// N-API calls this after its Rust TSFN callback has settled the batch.
extern "C" fn noop(_: sys::napi_env, _: sys::napi_callback_info) -> sys::napi_value {
    std::ptr::null_mut()
}

impl Completions {
    pub(super) fn new(env: &Env) -> Result<Self> {
        let promise: Function<(), ()> = env.get_global()?.get_named_property("Promise")?;
        let factory: Function<(), Object> = promise.get_named_property("withResolvers")?;
        let factory = factory.bind(promise)?.create_ref()?;

        let pending = Pending::default();
        let ready = Ready::default();
        // The TSFN owns its callback until finalization. A weak back-reference
        // lets it unref after the last result without keeping itself alive.
        let backref = Rc::new(std::cell::OnceCell::<Weak<Mutex<Signal>>>::new());
        let signal = env
            .create_function::<(), ()>("rentnerPdfCompletion", noop)?
            .build_threadsafe_function::<()>()
            .weak::<true>()
            .callee_handled::<false>()
            .build_callback({
                let pending = Rc::clone(&pending);
                let ready = Arc::clone(&ready);
                let backref = Rc::clone(&backref);
                let mut batch = Vec::new();
                move |ctx| {
                    {
                        let mut ready = lock(&ready);
                        let count = ready.len().min(BATCH_SIZE);
                        batch.extend(ready.drain(..count));
                    }
                    // Release both the borrow and the queue lock before
                    // converting values or calling any JavaScript function.
                    let mut first_failure = None;
                    for (id, rendered) in batch.drain(..) {
                        let resolver = pending.borrow_mut().remove(&id);
                        if let Some(resolver) = resolver
                            && let Err(error) = resolver.settle(&ctx.env, rendered)
                        {
                            first_failure.get_or_insert(error);
                        }
                    }
                    if pending.borrow().is_empty()
                        && let Some(signal) = backref.get().and_then(Weak::upgrade)
                    {
                        // Cloning an Arc does not change libuv's keep-alive flag.
                        #[allow(deprecated)]
                        lock(&signal).unref(&ctx.env)?;
                    }
                    first_failure.map_or(Ok(()), Err)
                }
            })?;
        let signal = Arc::new(Mutex::new(signal));
        backref.get_or_init(|| Arc::downgrade(&signal));
        Ok(Self {
            factory,
            pending,
            next_id: Cell::new(0),
            ready,
            signal,
        })
    }

    pub(super) fn register<'env>(
        &self,
        env: &'env Env,
        kind: OutputKind,
    ) -> Result<(Ticket, Object<'env>)> {
        let capability = self.factory.borrow_back(env)?.call(())?;
        let promise = capability.get_named_property("promise")?;
        let resolve: Function<Value, ()> = capability.get_named_property("resolve")?;
        let reject: Function<Error, ()> = capability.get_named_property("reject")?;
        let resolver = Resolver {
            kind,
            resolve: resolve.create_ref()?,
            reject: reject.create_ref()?,
        };
        let id = self.next_id.get();
        let next = id
            .checked_add(1)
            .ok_or_else(|| Error::from_reason("render id exhausted"))?;
        if self.pending.borrow().is_empty() {
            #[allow(deprecated)]
            lock(&self.signal).refer(env)?;
        }
        self.next_id.set(next);
        self.pending.borrow_mut().insert(id, resolver);
        Ok((
            Ticket {
                id,
                ready: Arc::clone(&self.ready),
                signal: Arc::clone(&self.signal),
            },
            promise,
        ))
    }
}
