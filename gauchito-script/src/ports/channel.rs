use std::rc::Rc;

use mlua::prelude::*;

use super::Port;
use crate::mailbox::Mailbox;
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

#[derive(Default)]
pub(crate) struct Channel(Rc<Mailbox<Answer>>);

impl Port for Channel {
    fn send(&self, _rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let value: LuaValue = request.at(3)?;

        if value.is_nil() {
            return Err(LuaError::runtime("send: nothing to send"));
        }

        if !self.0.send(Answer::value(value)) {
            return Ok(Some(Answer::failed("closed")));
        }

        Ok(Some(Answer::done()))
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        request.finish()?;

        if let Some(value) = self.0.take() {
            return Ok(Some(value));
        }

        if self.0.closed() {
            return Ok(Some(Answer::nothing()));
        }

        let value = self.0.recv(|_| true);

        rt.host.scheduler.wait(co, async move {
            match value.await {
                Ok(given) => Answer::of(move |lua| given.open().into_lua(lua)),
                Err(_) => Answer::nothing(),
            }
        });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.0.close();

        Ok(Some(Answer::done()))
    }
}
