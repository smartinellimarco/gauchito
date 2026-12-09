use std::io::IsTerminal;

use mlua::prelude::*;

use super::Port;
use super::stream::Stream;
use crate::ScriptRuntime;
use crate::requests::Answer;

pub(crate) struct Stdio(Stream);

impl Stdio {
    pub(crate) fn new() -> Stdio {
        Stdio(Stream::new(Box::new(tokio::io::stdin()), Some(Box::new(tokio::io::stdout()))))
    }
}

impl Port for Stdio {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        if rt.host.screen.borrow().as_ref().is_some_and(|screen| screen.taken()) {
            return Err(LuaError::runtime("send: the screen has the terminal"));
        }

        self.0.send(rt, co, request)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        if std::io::stdin().is_terminal() {
            return Err(LuaError::runtime("recv: stdin is the terminal"));
        }

        self.0.recv(rt, co, request)
    }

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        self.0.close(rt, co)
    }
}
