//! Cooperative cancellation (07 – Security, concurrency model): a render
//! checks its token at page and paragraph granularity and stops with
//! [`ErrorCode::Aborted`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, ErrorCode};

/// A flag that cancels the renders it is passed to
/// ([`RenderInput::with_cancel`](crate::RenderInput::with_cancel)).
///
/// Clones share the flag, so one clone can cancel from another thread while
/// the render runs. A cancelled render stops at its next check (every page
/// and every paragraph, and between the stages of a render) and fails with
/// [`ErrorCode::Aborted`]; a render that has not started yet stops at once.
///
/// ```
/// use rentnerpdf::{CancelToken, Engine, EngineOptions, ErrorCode, RenderInput};
///
/// let engine = Engine::new(EngineOptions::default())?;
/// let token = CancelToken::new();
/// token.cancel();
/// let input = RenderInput::new(br#"{"v":1,"pages":[{}]}"#).with_cancel(token);
/// let error = engine.render(input).unwrap_err();
/// assert_eq!(error.code(), ErrorCode::Aborted);
/// # Ok::<(), rentnerpdf::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// A token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancels every render this token (or a clone of it) was passed to.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Checks whether work using this token should stop.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::Aborted`] once the token is cancelled.
    pub fn check(&self) -> Result<(), Error> {
        if self.is_cancelled() {
            Err(Error::new(ErrorCode::Aborted, "the render was aborted"))
        } else {
            Ok(())
        }
    }
}

/// Two tokens are equal when they share the flag.
impl PartialEq for CancelToken {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CancelToken {}
