use std::cell::{Cell, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mlua::prelude::*;
use tokio::sync::{Notify, mpsc};
use tokio::task::{AbortHandle, spawn_blocking};

use gauchito_ui::Screen;

use crate::clipboard::Clipboard;
use crate::files::Files;
use crate::inbox::{Event, Inbox, Next};
use crate::requests::{Answer, event_table};

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

const BATCH: usize = 1024;
const PACE: Duration = Duration::from_millis(50);

struct Batch<T> {
    items: Vec<T>,
    sent: Instant,
    out: mpsc::UnboundedSender<Vec<T>>,
}

impl<T> Batch<T> {
    fn push(&mut self, item: T) {
        self.items.push(item);

        if self.items.len() >= BATCH || self.sent.elapsed() >= PACE {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.items.is_empty() {
            let _ = self.out.send(std::mem::take(&mut self.items));
        }

        self.sent = Instant::now();
    }
}

#[derive(Default)]
pub(crate) struct Host {
    pub(crate) inbox: Inbox,
    pub(crate) files: Files,
    pub(crate) clipboard: Clipboard,
    pub(crate) screen: RefCell<Option<Box<dyn Screen>>>,

    pub(crate) tasks: RefCell<HashMap<*const c_void, AbortHandle>>,
    pub(crate) ready: RefCell<VecDeque<(LuaThread, Answer)>>,
    pub(crate) main: RefCell<Option<LuaThread>>,
    pub(crate) done: Cell<bool>,
    pub(crate) error: RefCell<Option<String>>,
    pub(crate) wake: Notify,
}

impl Host {
    pub(crate) fn answer(&self, co: LuaThread, answer: Answer) {
        self.tasks.borrow_mut().remove(&co.to_pointer());
        self.ready.borrow_mut().push_back((co, answer));
        self.wake.notify_one();
    }

    pub(crate) fn wait(self: &Rc<Self>, co: LuaThread, work: impl Future<Output = Answer> + 'static) {
        let host = self.clone();
        let waiting = co.clone();
        let task = tokio::task::spawn_local(async move {
            let answer = work.await;

            host.answer(waiting, answer);
        });

        self.tasks.borrow_mut().insert(co.to_pointer(), task.abort_handle());
    }

    pub(crate) fn work<T: Send + 'static>(
        self: &Rc<Self>,
        co: LuaThread,
        work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
        answer: impl FnOnce(T) -> Answer + 'static,
    ) {
        self.wait(co, async move {
            let stop = Arc::new(AtomicBool::new(false));
            let _stop = StopOnDrop(stop.clone());
            let done = spawn_blocking(move || work(&stop)).await.expect("the work on a blocking thread never panics");

            match done {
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
        self.wait(co, async move {
            let stop = Arc::new(AtomicBool::new(false));
            let stopper = StopOnDrop(stop.clone());
            let (out, mut batches) = mpsc::unbounded_channel();
            let worker = spawn_blocking(move || {
                let mut batch = Batch { items: Vec::new(), sent: Instant::now(), out };
                let done = work(&stop, &mut |item| batch.push(item));

                batch.flush();

                done
            });

            while let Some(items) = batches.recv().await {
                if !deliver(items) {
                    break;
                }
            }

            drop(stopper);

            match worker.await.expect("the work on a blocking thread never panics") {
                Ok(()) => Answer::done(),
                Err(e) => Answer::failed(e.to_string()),
            }
        });
    }

    pub(crate) fn write<T: Send + 'static>(
        self: &Rc<Self>,
        co: LuaThread,
        work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
        answer: impl FnOnce(T) -> Answer + 'static,
    ) {
        let host = self.clone();

        self.files.begin_write();

        tokio::task::spawn_local(async move {
            let done = spawn_blocking(work).await;

            host.files.end_write();

            let answer = match done {
                Ok(Ok(done)) => answer(done),
                Ok(Err(e)) => Answer::failed(e.to_string()),
                Err(e) => Answer::failed(e.to_string()),
            };

            host.answer(co, answer);
            host.files.recheck();
        });
    }

    pub(crate) fn stop_waiting(&self, co: &LuaThread) {
        let task = self.tasks.borrow_mut().remove(&co.to_pointer());

        if let Some(task) = task {
            task.abort();
        }

        if self.inbox.reads(co) {
            self.inbox.take_reader();
        }
    }

    pub(crate) fn post(&self, event: Event) {
        self.inbox.push(event);
        self.deliver();
    }

    pub(crate) fn deliver(&self) {
        match self.inbox.next() {
            Next::Wait => {}
            Next::Event(co, event) => self.answer(co, Answer::table(move |lua| event_table(lua, event))),
            Next::Ended => {
                *self.error.borrow_mut() = Some("no input left".into());
                self.wake.notify_one();
            }
        }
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
