use std::cell::RefCell;
use std::fs::OpenOptions;
use std::process::Stdio;

use mlua::prelude::*;
use tokio::process::Child;

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::program::Program;
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

struct Process {
    child: RefCell<Child>,
    stream: Stream,
}

pub(crate) fn spawn(_rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let mut program = Program::of(request)?;
    let stderr: Option<String> = request.field("stderr")?;

    request.finish()?;

    let stderr = match stderr {
        Some(path) => match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => Stdio::from(file),
            Err(e) => return Ok(Some(Answer::failed(format!("{path}: {e}")))),
        },
        None => Stdio::null(),
    };

    program.command.stdin(Stdio::piped()).stderr(stderr);

    let mut child = match program.start() {
        Ok(child) => child,
        Err(e) => return Ok(Some(Answer::failed(e))),
    };

    let stdin = child.stdin.take().expect("spawned with a piped stdin");
    let stdout = child.stdout.take().expect("spawned with a piped stdout");
    let process = Process { child: RefCell::new(child), stream: Stream::new(Box::new(stdout), Box::new(stdin)) };

    Ok(Some(Answer::value(LuaPort::new(process))))
}

impl Port for Process {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        self.stream.send(rt, co, request)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        self.stream.recv(rt, co, request)
    }

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        self.stream.close(rt, co)
    }

    fn kill(&self) -> LuaResult<Option<Answer>> {
        let _ = self.child.borrow_mut().start_kill();

        Ok(Some(Answer::done()))
    }
}
