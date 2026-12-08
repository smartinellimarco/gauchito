use std::cell::RefCell;
use std::collections::VecDeque;

use mlua::prelude::*;

use super::Port;
use crate::ScriptRuntime;
use crate::requests::Answer;

#[derive(Default)]
struct Queue {
    values: VecDeque<LuaValue>,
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

impl Port for Channel {
    fn send(&self, rt: &ScriptRuntime, _co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        let value: LuaValue = request.get(3)?;
        let mut queue = self.0.borrow_mut();

        if value.is_nil() {
            return Err(LuaError::runtime("send: nothing to send"));
        }

        if queue.closed {
            return Ok(Some(Answer::failed("closed")));
        }

        match queue.waiting() {
            Some(reader) => rt.host.answer(reader, Answer::value(value)),
            None => queue.values.push_back(value),
        }

        Ok(Some(Answer::done()))
    }

    fn recv(&self, _rt: &ScriptRuntime, co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
        let mut queue = self.0.borrow_mut();

        if let Some(value) = queue.values.pop_front() {
            return Ok(Some(Answer::value(value)));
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
