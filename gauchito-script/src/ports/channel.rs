use mlua::prelude::*;

use super::Port;
use crate::ScriptRuntime;
use crate::mailbox::Mailbox;
use crate::requests::{Answer, Request};

#[derive(Default)]
pub(crate) struct Channel(Mailbox<Answer>);

impl Channel {
    pub(crate) fn push(&self, value: Answer) -> bool {
        self.0.send(value)
    }
}

impl Port for Channel {
    fn send(&self, _rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let value: LuaValue = request.at(3)?;

        if value.is_nil() {
            return Err(LuaError::runtime("send: nothing to send"));
        }

        if !self.push(Answer::value(value)) {
            return Ok(Some(Answer::failed("closed")));
        }

        Ok(Some(Answer::done()))
    }

    fn channel(&self) -> Option<&Channel> {
        Some(self)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        request.finish()?;

        if let Some(value) = self.0.take(|_| true) {
            return Ok(Some(value));
        }

        if self.0.closed() {
            return Ok(Some(Answer::nothing()));
        }

        let value = self.0.recv(|_| true);

        rt.host.scheduler.wait(co, async move { value.await.unwrap_or_else(|_| Answer::nothing()) });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.0.close();

        Ok(Some(Answer::done()))
    }
}
