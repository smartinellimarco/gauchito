use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// Tells a worker to stop once the coroutine that waits on it is cancelled, which drops the future
// holding this.
pub(super) struct CancelOnDrop(pub(super) Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
