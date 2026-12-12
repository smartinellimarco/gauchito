mod channel;
mod process;
mod socket;
mod stdio;
mod stream;
mod watch;

use std::rc::Rc;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::requests::Answer;

pub(crate) use channel::Channel;
pub(crate) use process::{environment, spawn};
pub(crate) use socket::{connect, listen};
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

    fn channel(&self) -> Option<&Channel> {
        None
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

    pub(crate) fn into(request: &LuaTable, who: &str) -> LuaResult<Option<Rc<dyn Port>>> {
        let port: Option<LuaUserDataRef<LuaPort>> = request.get("into")?;
        let Some(port) = port else {
            return Ok(None);
        };

        if port.0.channel().is_none() {
            return Err(LuaError::runtime(format!("{who}: into takes a channel")));
        }

        Ok(Some(port.0.clone()))
    }
}

impl LuaUserData for LuaPort {}
