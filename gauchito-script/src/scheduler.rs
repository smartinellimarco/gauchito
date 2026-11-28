use std::cell::RefMut;

use mlua::prelude::*;

use gauchito_ui::Screen;

use crate::requests::Answer;
use crate::{Event, Host, ScriptRuntime};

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

    // Spawns what `co` waits on, so a 'cancel' finds it.
    pub(crate) fn work(&self, co: &LuaThread, future: impl Future<Output = ()> + 'static) {
        let task = tokio::task::spawn_local(future);
        self.tasks.borrow_mut().insert(co.to_pointer(), task.abort_handle());
    }

    pub(crate) fn stop_waiting(&self, co: &LuaThread) {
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
}
