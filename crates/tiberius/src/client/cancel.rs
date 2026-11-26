// CHAIN-FORK: cancelling a running request from another task.
use futures_util::task::AtomicWaker;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug, Default)]
pub(crate) struct CancelState {
    requested: AtomicBool,
    waker: AtomicWaker,
}

impl CancelState {
    pub(crate) fn register(&self, waker: &std::task::Waker) {
        self.waker.register(waker);
    }

    pub(crate) fn take_requested(&self) -> bool {
        self.requested.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn clear(&self) {
        self.requested.store(false, Ordering::SeqCst);
    }
}

/// Asks the server to stop the request running on this connection.
///
/// `cancel` only sets a flag and wakes the task reading the response; that
/// task writes the TDS attention packet itself, so the connection never has
/// two writers. Calling it while no request is being read does nothing: the
/// flag is cleared when the next request starts.
#[derive(Debug, Clone)]
pub struct CancelHandle(pub(crate) Arc<CancelState>);

impl CancelHandle {
    pub fn cancel(&self) {
        self.0.requested.store(true, Ordering::SeqCst);
        self.0.waker.wake();
    }
}
