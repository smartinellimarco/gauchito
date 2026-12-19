use std::cell::RefCell;
use std::fs::OpenOptions;
use std::process::Stdio;

use mlua::prelude::*;
use tokio::process::{Child, Command};

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

struct Process {
    child: RefCell<Child>,
    stream: Stream,
}

pub(crate) fn environment(command: &mut Command, request: &Request) -> LuaResult<()> {
    let env: Option<LuaTable> = request.field("env")?;
    let Some(env) = env else { return Ok(()) };

    for pair in env.pairs::<String, String>() {
        let (name, value) = pair?;

        command.env(name, value);
    }

    Ok(())
}

pub(crate) fn spawn(_rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let argv = request.rest()?;
    let cwd: Option<String> = request.field("cwd")?;
    let stderr: Option<String> = request.field("stderr")?;
    let Some((program, args)) = argv.split_first() else {
        return Err(LuaError::runtime("spawn: no program to run"));
    };
    let mut command = Command::new(program);

    environment(&mut command, request)?;
    request.finish()?;

    let stderr = match stderr {
        Some(path) => match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => Stdio::from(file),
            Err(e) => return Ok(Some(Answer::failed(format!("{path}: {e}")))),
        },
        None => Stdio::null(),
    };

    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr).kill_on_drop(true);

    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return Ok(Some(Answer::failed(format!("{program}: {e}")))),
    };

    let stdin = child.stdin.take().expect("spawned with a piped stdin");
    let stdout = child.stdout.take().expect("spawned with a piped stdout");
    let process = Process { child: RefCell::new(child), stream: Stream::new(Box::new(stdout), Some(Box::new(stdin))) };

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
