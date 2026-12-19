mod channel;
mod found;
mod process;
mod socket;
mod stdio;
mod stream;
mod watch;

use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;

use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

pub(crate) use channel::Channel;
pub(crate) use found::Found;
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
}

pub(crate) struct LuaPort(RefCell<Option<Rc<dyn Port>>>);

impl LuaPort {
    pub(crate) fn new(port: impl Port + 'static) -> LuaPort {
        LuaPort(RefCell::new(Some(Rc::new(port))))
    }

    fn of(request: &Request) -> LuaResult<Rc<dyn Port>> {
        let port: LuaUserDataRef<LuaPort> = request.at(2)?;
        let port = port.0.borrow().clone();

        port.ok_or_else(|| LuaError::runtime(format!("{}: the block that held it ended", request.name())))
    }
}

impl LuaUserData for LuaPort {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Close, |_, this, _: LuaValue| {
            let port = this.0.borrow_mut().take();

            drop(port);

            Ok(())
        });
    }
}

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
