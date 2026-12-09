use std::cell::RefCell;
use std::fs::OpenOptions;
use std::process::Stdio;

use mlua::prelude::*;
use tokio::process::{Child, Command};

use super::stream::Stream;
use super::{LuaPort, Port};
use crate::ScriptRuntime;
use crate::requests::Answer;

struct Process {
    child: RefCell<Child>,
    stream: Stream,
}

pub(crate) fn environment(command: &mut Command, request: &LuaTable) -> LuaResult<()> {
    let env: Option<LuaTable> = request.get("env")?;
    let Some(env) = env else { return Ok(()) };

    for pair in env.pairs::<String, String>() {
        let (name, value) = pair?;

        command.env(name, value);
    }

    Ok(())
}

pub(crate) fn spawn(request: &LuaTable) -> LuaResult<Option<Answer>> {
    let argv: Vec<String> = request.sequence_values().skip(1).collect::<LuaResult<_>>()?;
    let cwd: Option<String> = request.get("cwd")?;
    let stderr: Option<String> = request.get("stderr")?;
    let Some((program, args)) = argv.split_first() else {
        return Err(LuaError::runtime("spawn: no program to run"));
    };

    let stderr = match stderr {
        Some(path) => match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => Stdio::from(file),
            Err(e) => return Ok(Some(Answer::failed(format!("{path}: {e}")))),
        },
        None => Stdio::null(),
    };

    let mut command = Command::new(program);

    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr).kill_on_drop(true);

    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    environment(&mut command, request)?;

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
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        self.stream.send(rt, co, request)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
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
