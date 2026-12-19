use std::cell::{RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mlua::prelude::*;
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;

use gauchito_ui::Screen;

use crate::Event;
use crate::clipboard::Clipboard;
use crate::files::Files;
use crate::mailbox::Mailbox;
use crate::requests::Answer;
use crate::scheduler::Scheduler;

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// Work on a thread of its own. Dropping it raises the flag the work looks at to stop. A panic there
// is a failure like any other, so whoever waits always gets an answer.
fn on_worker<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
) -> impl Future<Output = anyhow::Result<T>> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopper = StopOnDrop(stop.clone());
    let worker = spawn_blocking(move || work(&stop));

    async move {
        let _stopper = stopper;

        worker.await?
    }
}

const BATCH: usize = 16384;
const PACE: Duration = Duration::from_millis(50);

pub(crate) struct Host {
    pub(crate) scheduler: Rc<Scheduler>,
    pub(crate) inbox: Mailbox<Event>,
    pub(crate) files: Files,
    pub(crate) clipboard: Clipboard,
    pub(crate) screen: RefCell<Option<Box<dyn Screen>>>,
}

impl Host {
    pub(crate) fn new(lua: &Lua) -> LuaResult<Host> {
        Ok(Host {
            scheduler: Rc::new(Scheduler::new(lua)?),
            inbox: Mailbox::default(),
            files: Files::default(),
            clipboard: Clipboard::default(),
            screen: RefCell::default(),
        })
    }

    pub(crate) fn work<T: Send + 'static>(
        self: &Rc<Self>,
        co: LuaThread,
        work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
        answer: impl FnOnce(T) -> Answer + 'static,
    ) {
        self.scheduler.wait(co, async move {
            match on_worker(work).await {
                Ok(done) => answer(done),
                Err(e) => Answer::failed(e.to_string()),
            }
        });
    }

    pub(crate) fn stream<T: Send + 'static>(
        self: &Rc<Self>,
        co: LuaThread,
        work: impl FnOnce(&AtomicBool, &mut dyn FnMut(T)) -> anyhow::Result<()> + Send + 'static,
        deliver: impl Fn(Vec<T>) -> bool + 'static,
    ) {
        self.scheduler.wait(co, async move {
            let (out, mut found) = mpsc::unbounded_channel();
            let worker = on_worker(move |stop| {
                work(stop, &mut |item| {
                    let _ = out.send(item);
                })
            });
            let mut items = Vec::new();

            while found.recv_many(&mut items, BATCH).await > 0 {
                if !deliver(std::mem::take(&mut items)) {
                    return Answer::done();
                }

                tokio::time::sleep(PACE).await;
            }

            match worker.await {
                Ok(()) => Answer::done(),
                Err(e) => Answer::failed(e.to_string()),
            }
        });
    }

    pub(crate) fn write<T: Send + 'static>(
        self: &Rc<Self>,
        co: LuaThread,
        folders: impl FnOnce() -> Vec<PathBuf> + Send + 'static,
        work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
        answer: impl FnOnce(T) -> Answer + 'static,
    ) {
        let host = self.clone();

        self.files.begin_write();

        // Leaving the folders, waking who waits on them and answering go in one turn, so the answer of
        // a write comes before anyone else hears of it.
        self.scheduler.finish(co, async move {
            let folders = on_worker(|_| Ok(folders())).await.unwrap_or_default();

            host.files.enter(&folders);

            let done = on_worker(|_| work()).await;

            host.files.leave(&folders);
            host.files.end_write();
            host.files.recheck();

            match done {
                Ok(done) => answer(done),
                Err(e) => Answer::failed(e.to_string()),
            }
        });
    }

    pub(crate) fn post(&self, event: Event) {
        self.inbox.send(event);
    }

    pub(crate) fn screen(&self, what: &str) -> LuaResult<RefMut<'_, Box<dyn Screen>>> {
        let screen = RefMut::filter_map(self.screen.borrow_mut(), Option::as_mut);

        match screen {
            Ok(mut screen) => {
                screen.take().map_err(LuaError::external)?;

                Ok(screen)
            }
            Err(_) => Err(LuaError::runtime(format!("{what}: no terminal at the top level, or when stdout isn't one"))),
        }
    }
}
