use std::cell::{RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_ui::Screen;

use crate::clipboard::Clipboard;
use crate::files::Files;
use crate::mailbox::Mailbox;
use crate::scheduler::Scheduler;
use crate::{Answer, Event};

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// Work on a thread of its own. Dropping it raises the flag the work looks at to stop. A panic there
// is a failure like any other, so whoever waits always gets an answer.
pub(crate) fn on_worker<T: Send + 'static>(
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

pub(crate) struct Host {
    pub(crate) scheduler: Rc<Scheduler>,
    pub(crate) inbox: Rc<Mailbox<Event>>,
    pub(crate) files: Rc<Files>,
    pub(crate) clipboard: Clipboard,
    pub(crate) screen: RefCell<Option<Box<dyn Screen>>>,
}

impl Host {
    pub(crate) fn new(lua: &Lua) -> LuaResult<Host> {
        Ok(Host {
            scheduler: Rc::new(Scheduler::new(lua)?),
            inbox: Rc::default(),
            files: Rc::default(),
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
            Err(_) => Err(LuaError::runtime(format!("{what}: no terminal, since stdout isn't one"))),
        }
    }
}
