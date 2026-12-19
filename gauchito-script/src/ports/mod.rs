mod channel;
mod process;
mod socket;
mod stdio;
mod stream;
mod watch;

use std::rc::Rc;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::requests::{Answer, Request};

pub(crate) use channel::Channel;
pub(crate) use process::{environment, spawn};
pub(crate) use socket::{connect, listen};
pub(crate) use stdio::Stdio;
pub(crate) use watch::watch;

pub(crate) trait Port {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>>;

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>>;

    fn send(&self, _rt: &ScriptRuntime, _co: LuaThread, _request: &Request) -> LuaResult<Option<Answer>> {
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

    fn of(request: &Request) -> LuaResult<Rc<dyn Port>> {
        let port: LuaUserDataRef<LuaPort> = request.at(2)?;

        Ok(port.0.clone())
    }

    pub(crate) fn into(request: &Request, who: &str) -> LuaResult<Option<Rc<dyn Port>>> {
        let port: Option<LuaUserDataRef<LuaPort>> = request.field("into")?;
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

pub(crate) fn send(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    request.finish()?;

    LuaPort::of(request)?.send(rt, co, request)
}

// Which fields it takes depends on the port, so each port finishes the request.
pub(crate) fn recv(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    LuaPort::of(request)?.recv(rt, co, request)
}

pub(crate) fn close(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    request.finish()?;

    LuaPort::of(request)?.close(rt, co)
}

pub(crate) fn kill(_rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    request.finish()?;

    LuaPort::of(request)?.kill()
}
