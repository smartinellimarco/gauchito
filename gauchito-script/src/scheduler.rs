use std::cell::RefMut;

use mlua::prelude::*;

use gauchito_ui::{Input, Screen};

use crate::requests::Answer;
use crate::{Event, Host, Reader, ScriptRuntime};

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

impl Host {
    // There is none at the top level of the config, and never one when stdout isn't a terminal.
    pub(crate) fn screen(&self, what: &str) -> LuaResult<RefMut<'_, Box<dyn Screen>>> {
        let screen = RefMut::filter_map(self.screen.borrow_mut(), Option::as_mut);

        screen.map_err(|_| LuaError::runtime(format!("{what}: no terminal at the top level, or when stdout isn't one")))
    }

    pub(crate) fn answer(&self, co: LuaThread, answer: Answer) {
        self.tasks.borrow_mut().remove(&co.to_pointer());
        self.ready.borrow_mut().push_back((co, answer));
        self.wake.notify_one();
    }

    // Hands the reader the first event it accepts; the others stay queued, in order.
    pub(crate) fn deliver(&self) {
        let found = {
            let reader = self.reader.borrow();
            let Some(reader) = reader.as_ref() else {
                return;
            };
            let accepted = |event: &Event| match &reader.only {
                Some(only) => event.kind().as_ref() == Some(only),
                None => true,
            };
            self.queue.borrow().iter().position(accepted)
        };
        match found {
            Some(at) => {
                let event = self.queue.borrow_mut().remove(at);
                if let (Some(reader), Some(event)) = (self.take_reader(), event) {
                    self.answer(reader.co, Answer::Event(event));
                }
            }
            None if self.closed.get() => {
                *self.error.borrow_mut() = Some("no input left".into());
                self.wake.notify_one();
            }
            None => {}
        }
    }

    pub(crate) fn take_reader(&self) -> Option<Reader> {
        let reader = self.reader.borrow_mut().take()?;
        if let Some(timer) = &reader.timer {
            timer.abort();
        }
        Some(reader)
    }

    // Spawns what `co` waits on, so a 'cancel' finds it.
    pub(crate) fn work(&self, co: &LuaThread, future: impl Future<Output = ()> + 'static) {
        let task = tokio::task::spawn_local(future);
        self.tasks.borrow_mut().insert(co.to_pointer(), task.abort_handle());
    }

    fn stop_waiting(&self, co: &LuaThread) {
        if let Some(task) = self.tasks.borrow_mut().remove(&co.to_pointer()) {
            task.abort();
        }
        let reading = self.reader.borrow().as_ref().is_some_and(|r| r.co == *co);
        if reading {
            self.take_reader();
        }
    }
}

impl ScriptRuntime {
    pub(crate) fn step(&self, co: LuaThread, answer: Answer) {
        // Closed while its answer waited here.
        if co.status() != LuaThreadStatus::Resumable {
            return;
        }
        let is_main = self.host.main.borrow().as_ref() == Some(&co);
        if let Err(e) = self.try_step(co, answer) {
            if is_main {
                *self.host.error.borrow_mut() = Some(e.to_string());
            } else {
                self.host.queue.borrow_mut().push_back(Event::Failure(e.to_string()));
                self.host.deliver();
            }
        }
    }

    // Runs `co` until it parks on a request or returns; a request that answers at once lets it go on.
    fn try_step(&self, co: LuaThread, answer: Answer) -> LuaResult<()> {
        let mut answer = answer;

        loop {
            let args = answer.into_lua(&self.lua)?;
            let request: LuaValue = co.resume(args)?;

            if co.status() == LuaThreadStatus::Finished {
                if self.host.main.borrow().as_ref() == Some(&co) {
                    self.host.done.set(true);
                }
                return Ok(());
            }

            match self.ask(co.clone(), request)? {
                Some(now) => answer = now,
                None => return Ok(()),
            }
        }
    }

    // Stops what `target` waits on and closes it. An answer already queued for it is dropped when
    // its turn comes, and a save goes on: a file is never left half written.
    pub(crate) fn cancel(&self, co: &LuaThread, target: LuaThread) -> LuaResult<()> {
        if *co == target {
            return Err(LuaError::runtime("cancel: a coroutine can't cancel itself"));
        }
        self.host.stop_waiting(&target);
        let library: LuaTable = self.lua.globals().get("coroutine")?;
        let close: LuaFunction = library.get("close")?;
        close.call::<LuaMultiValue>(&target)?;
        if self.host.main.borrow().as_ref() == Some(&target) {
            self.host.done.set(true);
        }
        Ok(())
    }
}
