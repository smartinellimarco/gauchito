use std::cell::RefCell;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mlua::prelude::*;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, Notify};

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::ScriptRuntime;
use crate::requests::Answer;

struct Listening {
    listener: Arc<Mutex<UnixListener>>,
    _held: File,
}

struct Listener {
    path: PathBuf,
    listening: RefCell<Option<Listening>>,
    closed: Arc<Notify>,
}

struct Connection(Stream);

fn connection(socket: UnixStream) -> LuaPort {
    let (source, sink) = socket.into_split();

    LuaPort::new(Connection(Stream::new(Box::new(source), Some(Box::new(sink)))))
}

fn hold(path: &str) -> Result<File, ErrorKind> {
    let lock = File::options().create(true).append(true).open(format!("{path}.lock")).map_err(|e| e.kind())?;

    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(ErrorKind::AddrInUse),
        Err(TryLockError::Error(e)) => Err(e.kind()),
    }
}

fn left_behind(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_socket(),
        Err(_) => false,
    }
}

fn bind(path: &str) -> Result<Listening, ErrorKind> {
    let held = hold(path)?;

    if left_behind(Path::new(path)) {
        std::fs::remove_file(path).map_err(|e| e.kind())?;
    }

    let listener = UnixListener::bind(path).map_err(|e| e.kind())?;

    Ok(Listening { listener: Arc::new(Mutex::new(listener)), _held: held })
}

pub(crate) fn listen(request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    let listening = match bind(&path) {
        Ok(listening) => listening,
        Err(ErrorKind::AddrInUse) => return Ok(Some(Answer::failed("exists"))),
        Err(ErrorKind::NotFound) => return Ok(Some(Answer::failed("no folder"))),
        Err(kind) => return Ok(Some(Answer::failed(kind.to_string()))),
    };
    let listener =
        Listener { path: path.into(), listening: RefCell::new(Some(listening)), closed: Arc::new(Notify::new()) };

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

            self.closed.notify_waiters();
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
        let listener = match self.listening.borrow().as_ref() {
            Some(listening) => listening.listener.clone(),
            None => return Ok(Some(Answer::nothing())),
        };
        let Ok(listener) = listener.try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };
        let closed = self.closed.clone();

        rt.host.wait(co, async move {
            tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok((socket, _)) => Answer::of(move |lua| connection(socket).into_lua_multi(lua)),
                    Err(_) => Answer::nothing(),
                },
                _ = closed.notified() => Answer::nothing(),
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
