use std::cell::{Cell, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::Rc;

use mlua::prelude::*;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use gauchito_core::disk;
use gauchito_ui::{Input, Screen};

use crate::requests::{Answer, event_table};

pub(crate) enum Event {
    Input(Input),
    Posted(LuaTable),
    // A background coroutine ended with this error.
    Failure(String),
}

// The one coroutine waiting on 'input'.
pub(crate) struct Reader {
    pub(crate) co: LuaThread,
    pub(crate) only: Option<String>,
    pub(crate) timer: Option<AbortHandle>,
}

// What the host loop and the coroutines it resumes share; `wake` tells the host loop to look again.
#[derive(Default)]
pub(crate) struct Host {
    // Input: the events that came in, and the one coroutine that reads them.
    pub(crate) queue: RefCell<VecDeque<Event>>,
    pub(crate) reader: RefCell<Option<Reader>>,
    // Nothing else can reach the queue from outside once the input channel closes.
    pub(crate) closed: Cell<bool>,

    // Coroutines: what each one waits on, so 'cancel' can stop it. A save stays out: it always
    // finishes.
    pub(crate) tasks: RefCell<HashMap<*const c_void, AbortHandle>>,
    // Coroutines whose request was answered, waiting for the host loop to resume them with it.
    pub(crate) ready: RefCell<VecDeque<(LuaThread, Answer)>>,
    // The function the config returned; the run is done once it returns.
    pub(crate) main: RefCell<Option<LuaThread>>,
    pub(crate) done: Cell<bool>,
    pub(crate) error: RefCell<Option<String>>,
    pub(crate) wake: Notify,

    // Files: writes still going; a reported change waits for them to answer first, and gau for them
    // to end.
    pub(crate) writing: Cell<usize>,
    // Wakes every 'changed' to look again: a watcher event, or the end of a write.
    pub(crate) changes: Notify,
    // Started the first time a 'changed' watches a folder.
    pub(crate) watcher: RefCell<Option<disk::Watcher>>,

    // The terminal: empty while the config loads, before it starts.
    pub(crate) screen: RefCell<Option<Box<dyn Screen>>>,
    // One clipboard for the whole run: on X11 and Wayland whoever copies keeps serving the text, and
    // dropping it loses what was copied. It is made the first time it is asked for.
    pub(crate) clipboard: RefCell<Option<arboard::Clipboard>>,
}

impl Host {
    pub(crate) fn answer(&self, co: LuaThread, answer: Answer) {
        self.tasks.borrow_mut().remove(&co.to_pointer());
        self.ready.borrow_mut().push_back((co, answer));
        self.wake.notify_one();
    }

    // Spawns what `co` waits on, so a 'cancel' finds it, and hands the answer over once it is done.
    pub(crate) fn wait(self: &Rc<Self>, co: LuaThread, work: impl Future<Output = Answer> + 'static) {
        let host = self.clone();
        let waiting = co.clone();
        let task = tokio::task::spawn_local(async move {
            let answer = work.await;

            host.answer(waiting, answer);
        });

        self.tasks.borrow_mut().insert(co.to_pointer(), task.abort_handle());
    }

    pub(crate) fn stop_waiting(&self, co: &LuaThread) {
        let task = self.tasks.borrow_mut().remove(&co.to_pointer());

        if let Some(task) = task {
            task.abort();
        }

        let reading = match self.reader.borrow().as_ref() {
            Some(reader) => reader.co == *co,
            None => false,
        };

        if reading {
            self.take_reader();
        }
    }

    // Hands the reader the first event it accepts; the others stay queued, in order.
    pub(crate) fn deliver(&self) {
        let only = {
            let reader = self.reader.borrow();
            let Some(reader) = reader.as_ref() else {
                return;
            };

            reader.only.clone()
        };

        let mut found = None;

        for (at, event) in self.queue.borrow().iter().enumerate() {
            let accepted = match &only {
                Some(only) => event.kind().as_deref() == Some(only.as_str()),
                None => true,
            };

            if accepted {
                found = Some(at);
                break;
            }
        }

        let Some(at) = found else {
            if self.closed.get() {
                *self.error.borrow_mut() = Some("no input left".into());
                self.wake.notify_one();
            }
            return;
        };

        let Some(event) = self.queue.borrow_mut().remove(at) else {
            return;
        };
        let Some(reader) = self.take_reader() else {
            return;
        };

        self.answer(reader.co, Answer::table(move |lua| event_table(lua, event)));
    }

    pub(crate) fn take_reader(&self) -> Option<Reader> {
        let reader = self.reader.borrow_mut().take()?;

        if let Some(timer) = &reader.timer {
            timer.abort();
        }

        Some(reader)
    }

    pub(crate) fn recheck(&self) {
        self.changes.notify_waiters();
    }

    // There is none at the top level of the config, and never one when stdout isn't a terminal.
    pub(crate) fn screen(&self, what: &str) -> LuaResult<RefMut<'_, Box<dyn Screen>>> {
        let screen = RefMut::filter_map(self.screen.borrow_mut(), Option::as_mut);

        match screen {
            Ok(screen) => Ok(screen),
            Err(_) => Err(LuaError::runtime(format!("{what}: no terminal at the top level, or when stdout isn't one"))),
        }
    }

    pub(crate) fn take_clipboard(&self) -> Result<arboard::Clipboard, String> {
        let kept = self.clipboard.borrow_mut().take();

        match kept {
            Some(clipboard) => Ok(clipboard),
            None => arboard::Clipboard::new().map_err(|e| e.to_string()),
        }
    }

    pub(crate) fn keep_clipboard(&self, clipboard: arboard::Clipboard) {
        *self.clipboard.borrow_mut() = Some(clipboard);
    }
}

impl Event {
    fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Signal(_)) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }
}
