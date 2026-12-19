use std::cell::RefCell;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mlua::prelude::*;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, Notify};

use gauchito_core::disk::Refused;

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

struct Accepting {
    listener: UnixListener,
    next: Option<UnixStream>,
}

struct Listening {
    accepting: Arc<Mutex<Accepting>>,
    held: File,
}

struct Listener {
    path: PathBuf,
    listening: RefCell<Option<Listening>>,
    closed: Arc<Notify>,
}

fn connection(socket: UnixStream) -> LuaPort {
    let (source, sink) = socket.into_split();

    LuaPort::new(Stream::new(Box::new(source), Box::new(sink)))
}

fn lock_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();

    name.push(".lock");

    name.into()
}

fn still_there(lock: &File, at: &Path) -> bool {
    match (lock.metadata(), std::fs::metadata(at)) {
        (Ok(held), Ok(named)) => held.dev() == named.dev() && held.ino() == named.ino(),
        _ => false,
    }
}

fn hold(path: &Path) -> Result<File, ErrorKind> {
    let at = lock_of(path);

    loop {
        let lock = File::options().create(true).append(true).open(&at).map_err(|e| e.kind())?;

        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(ErrorKind::AddrInUse),
            Err(TryLockError::Error(e)) => return Err(e.kind()),
        }

        if still_there(&lock, &at) {
            return Ok(lock);
        }
    }
}

fn left_behind(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_socket(),
        Err(_) => false,
    }
}

fn bind(path: &Path) -> Result<Listening, ErrorKind> {
    let held = hold(path)?;

    if left_behind(path) {
        std::fs::remove_file(path).map_err(|e| e.kind())?;
    }

    match UnixListener::bind(path) {
        Ok(listener) => Ok(Listening { accepting: Arc::new(Mutex::new(Accepting { listener, next: None })), held }),
        Err(e) => {
            let _ = std::fs::remove_file(lock_of(path));

            Err(e.kind())
        }
    }
}

pub(crate) fn listen(_rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;

    request.finish()?;

    let path = PathBuf::from(path);

    let listening = match bind(&path) {
        Ok(listening) => listening,
        Err(ErrorKind::AddrInUse) => return Ok(Some(Answer::failed(Refused::Exists.to_string()))),
        Err(ErrorKind::NotFound) => return Ok(Some(Answer::failed(Refused::NoFolder.to_string()))),
        Err(ErrorKind::InvalidInput) => return Ok(Some(Answer::failed("too long"))),
        Err(kind) => return Ok(Some(Answer::failed(kind.to_string()))),
    };
    let listener = Listener { path, listening: RefCell::new(Some(listening)), closed: Arc::new(Notify::new()) };

    Ok(Some(Answer::value(LuaPort::new(listener))))
}

pub(crate) fn connect(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;

    request.finish()?;

    rt.host.scheduler.wait(co, async move {
        match UnixStream::connect(&path).await {
            Ok(socket) => Answer::of(move |lua| connection(socket).into_lua_multi(lua)),
            Err(e) if e.kind() == ErrorKind::NotFound => Answer::failed(Refused::Missing.to_string()),
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => Answer::failed("nobody listens"),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

async fn accept(accepting: Arc<Mutex<Accepting>>) -> Answer {
    let mut accepting = accepting.lock_owned().await;

    if accepting.next.is_none() {
        match accepting.listener.accept().await {
            Ok((socket, _)) => accepting.next = Some(socket),
            Err(e) => return Answer::failed(e.to_string()),
        }
    }

    Answer::of(move |lua| accepting.next.take().map(connection).into_lua_multi(lua))
}

impl Listener {
    fn stop(&self) {
        if let Some(listening) = self.listening.borrow_mut().take() {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_file(lock_of(&self.path));

            drop(listening.held);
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
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        request.finish()?;

        let accepting = match self.listening.borrow().as_ref() {
            Some(listening) => listening.accepting.clone(),
            None => return Ok(Some(Answer::nothing())),
        };
        let closed = self.closed.clone().notified_owned();

        rt.host.scheduler.wait(co, async move {
            tokio::select! {
                answer = accept(accepting) => answer,
                _ = closed => Answer::nothing(),
            }
        });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.stop();

        Ok(Some(Answer::done()))
    }
}
