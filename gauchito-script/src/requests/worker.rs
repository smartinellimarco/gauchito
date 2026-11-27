use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;

// What touches the disk runs on a blocking thread, so typing goes on meanwhile.
pub(super) async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string()).and_then(|done| done.map_err(|e| e.to_string()))
}

// A worker that stops when the coroutine that waits on it is cancelled.
pub(super) async fn cancellable<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let flag = Arc::new(AtomicBool::new(false));
    let _cancel = CancelOnDrop(flag.clone());
    worker(move || work(&flag)).await
}

// Set when the coroutine that waits is cancelled, which drops the future holding this.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub(super) fn answer_later(rt: &ScriptRuntime, co: LuaThread, answer: impl Future<Output = Answer> + 'static) {
    let host = rt.host.clone();
    let waiting = co.clone();
    rt.host.work(&waiting, async move {
        let answer = answer.await;
        host.answer(co, answer);
    });
}
