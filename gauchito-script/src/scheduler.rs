use mlua::prelude::*;

use crate::requests::Answer;
use crate::{Event, ScriptRuntime};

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
