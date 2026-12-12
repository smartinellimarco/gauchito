use std::cell::RefCell;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Mutex;

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::ScriptRuntime;
use crate::requests::Answer;

struct Listener {
    path: PathBuf,
    listening: RefCell<Option<Arc<Mutex<UnixListener>>>>,
}

struct Connection(Stream);

fn connection(socket: UnixStream) -> LuaPort {
    let (source, sink) = socket.into_split();

    LuaPort::new(Connection(Stream::new(Box::new(source), Some(Box::new(sink)))))
}

pub(crate) fn listen(request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) if e.kind() == ErrorKind::AddrInUse => return Ok(Some(Answer::failed("exists"))),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Some(Answer::failed("no folder"))),
        Err(e) => return Ok(Some(Answer::failed(e.to_string()))),
    };
    let listener = Listener { path: path.into(), listening: RefCell::new(Some(Arc::new(Mutex::new(listener)))) };

    Ok(Some(Answer::value(LuaPort::new(listener))))
}

pub(crate) fn connect(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.wait(co, async move {
        match UnixStream::connect(&path).await {
            Ok(socket) => Answer::of(move |lua| connection(socket).into_lua_multi(lua)),
            Err(e) if e.kind() == ErrorKind::NotFound => Answer::failed("missing"),
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => Answer::failed("nobody listens"),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

impl Listener {
    fn stop(&self) {
        if self.listening.borrow_mut().take().is_some() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Port for Listener {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
        let Some(listening) = self.listening.borrow().clone() else {
            return Ok(Some(Answer::nothing()));
        };
        let Ok(listener) = listening.try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };

        rt.host.wait(co, async move {
            match listener.accept().await {
                Ok((socket, _)) => Answer::of(move |lua| connection(socket).into_lua_multi(lua)),
                Err(_) => Answer::nothing(),
            }
        });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.stop();

        Ok(Some(Answer::done()))
    }
}

impl Port for Connection {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        self.0.send(rt, co, request)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        self.0.recv(rt, co, request)
    }

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        self.0.close(rt, co)
    }
}
