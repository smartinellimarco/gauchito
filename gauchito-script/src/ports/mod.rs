mod channel;
mod process;
mod stdio;
mod stream;
mod watch;

use std::rc::Rc;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::requests::Answer;

pub(crate) use channel::Channel;
pub(crate) use process::{environment, spawn};
pub(crate) use stdio::Stdio;
pub(crate) use watch::watch;

pub(crate) trait Port {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>>;

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>>;

    fn send(&self, _rt: &ScriptRuntime, _co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
        Err(LuaError::runtime("send: nothing can be sent there"))
    }

    fn kill(&self) -> LuaResult<Option<Answer>> {
        Err(LuaError::runtime("kill: not a program"))
    }
}

pub(crate) struct LuaPort(pub(crate) Rc<dyn Port>);

impl LuaPort {
    pub(crate) fn new(port: impl Port + 'static) -> LuaPort {
        LuaPort(Rc::new(port))
    }

    pub(crate) fn of(request: &LuaTable) -> LuaResult<Rc<dyn Port>> {
        let port: LuaUserDataRef<LuaPort> = request.get(2)?;

        Ok(port.0.clone())
    }
}

impl LuaUserData for LuaPort {}
