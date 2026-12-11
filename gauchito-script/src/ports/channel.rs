use std::cell::RefCell;
use std::collections::VecDeque;

use mlua::prelude::*;

use super::Port;
use crate::requests::Answer;
use crate::{Host, ScriptRuntime};

#[derive(Default)]
struct Queue {
    values: VecDeque<Answer>,
    reader: Option<LuaThread>,
    closed: bool,
}

impl Queue {
    fn busy(&self) -> bool {
        match &self.reader {
            Some(reader) => reader.status() == LuaThreadStatus::Resumable,
            None => false,
        }
    }

    fn waiting(&mut self) -> Option<LuaThread> {
        let reader = self.reader.take()?;

        if reader.status() != LuaThreadStatus::Resumable {
            return None;
        }

        Some(reader)
    }
}

#[derive(Default)]
pub(crate) struct Channel(RefCell<Queue>);

impl Channel {
    pub(crate) fn push(&self, host: &Host, value: Answer) -> bool {
        let mut queue = self.0.borrow_mut();

        if queue.closed {
            return false;
        }

        match queue.waiting() {
            Some(reader) => host.answer(reader, value),
            None => queue.values.push_back(value),
        }

        true
    }
}

impl Port for Channel {
    fn send(&self, rt: &ScriptRuntime, _co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        let value: LuaValue = request.get(3)?;

        if value.is_nil() {
            return Err(LuaError::runtime("send: nothing to send"));
        }

        if !self.push(&rt.host, Answer::value(value)) {
            return Ok(Some(Answer::failed("closed")));
        }

        Ok(Some(Answer::done()))
    }

    fn channel(&self) -> Option<&Channel> {
        Some(self)
    }

    fn recv(&self, _rt: &ScriptRuntime, co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
        let mut queue = self.0.borrow_mut();

        if let Some(value) = queue.values.pop_front() {
            return Ok(Some(value));
        }

        if queue.closed {
            return Ok(Some(Answer::nothing()));
        }

        if queue.busy() {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        }

        queue.reader = Some(co);

        Ok(None)
    }

    fn close(&self, rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        let mut queue = self.0.borrow_mut();

        queue.closed = true;

        if let Some(reader) = queue.waiting() {
            rt.host.answer(reader, Answer::nothing());
        }

        Ok(Some(Answer::done()))
    }
}
