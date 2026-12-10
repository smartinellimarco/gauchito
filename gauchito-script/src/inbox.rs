use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use mlua::prelude::*;
use tokio::task::AbortHandle;

use gauchito_ui::Input;

pub(crate) enum Event {
    Input(Input),
    Posted(LuaTable),
    Failure(String),
}

impl Event {
    fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Paste(_)) => Some("paste".into()),
            Event::Input(Input::Signal(_)) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }
}

pub(crate) struct Reader {
    pub(crate) co: LuaThread,
    pub(crate) only: Option<String>,
    pub(crate) timer: Option<AbortHandle>,
}

impl Reader {
    fn accepts(&self, event: &Event) -> bool {
        match &self.only {
            Some(only) => event.kind().as_deref() == Some(only.as_str()),
            None => true,
        }
    }
}

pub(crate) enum Next {
    Wait,
    Ended,
    Event(LuaThread, Event),
}

#[derive(Default)]
pub(crate) struct Inbox {
    queue: RefCell<VecDeque<Event>>,
    reader: RefCell<Option<Reader>>,
    closed: Cell<bool>,
}

impl Inbox {
    pub(crate) fn push(&self, event: Event) {
        self.queue.borrow_mut().push_back(event);
    }

    pub(crate) fn close(&self) {
        self.closed.set(true);
    }

    pub(crate) fn busy(&self) -> bool {
        self.reader.borrow().is_some()
    }

    pub(crate) fn read(&self, reader: Reader) {
        *self.reader.borrow_mut() = Some(reader);
    }

    pub(crate) fn reads(&self, co: &LuaThread) -> bool {
        match self.reader.borrow().as_ref() {
            Some(reader) => reader.co == *co,
            None => false,
        }
    }

    #[cfg(test)]
    pub(crate) fn timed(&self) -> bool {
        match self.reader.borrow().as_ref() {
            Some(reader) => reader.timer.is_some(),
            None => false,
        }
    }

    pub(crate) fn take_reader(&self) -> Option<LuaThread> {
        let reader = self.reader.borrow_mut().take()?;

        if let Some(timer) = &reader.timer {
            timer.abort();
        }

        Some(reader.co)
    }

    pub(crate) fn next(&self) -> Next {
        let found = match self.reader.borrow().as_ref() {
            Some(reader) => self.queue.borrow().iter().position(|event| reader.accepts(event)),
            None => return Next::Wait,
        };

        let Some(at) = found else {
            return if self.closed.get() { Next::Ended } else { Next::Wait };
        };

        let event = self.queue.borrow_mut().remove(at).expect("found in the queue");
        let co = self.take_reader().expect("a reader was waiting");

        Next::Event(co, event)
    }
}
