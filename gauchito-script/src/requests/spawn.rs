use std::fs::OpenOptions;
use std::process::Stdio;

use mlua::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::{LuaProcess, Text};

enum Until {
    Delimiter(Vec<u8>),
    Bytes(usize),
}

pub(super) fn spawn(request: &LuaTable) -> LuaResult<Option<Answer>> {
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

    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(stderr).kill_on_drop(true);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    match command.spawn() {
        Ok(child) => Ok(Some(Answer::value(LuaProcess::new(child)))),
        Err(e) => Ok(Some(Answer::failed(format!("{program}: {e}")))),
    }
}

pub(super) fn send(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let process: LuaUserDataRef<LuaProcess> = request.get(2)?;
    let text = Text::read(request.get(3)?, "send")?;
    let stdin = process.0.stdin.clone();
    let (sent, answer) = tokio::sync::oneshot::channel();

    tokio::task::spawn_local(async move {
        let mut stdin = stdin.lock().await;

        let result = match stdin.as_mut() {
            Some(stdin) => write(stdin, &text).await,
            None => Err("closed".to_string()),
        };

        let _ = sent.send(result);
    });

    rt.host.wait(co, async move {
        match answer.await {
            Ok(Ok(())) => Answer::done(),
            Ok(Err(e)) => Answer::failed(e),
            Err(_) => Answer::failed("closed"),
        }
    });

    Ok(None)
}

async fn write(stdin: &mut tokio::process::ChildStdin, text: &Text) -> Result<(), String> {
    for chunk in text.chunks() {
        stdin.write_all(chunk).await.map_err(|e| e.to_string())?;
    }

    stdin.flush().await.map_err(|e| e.to_string())
}

pub(super) fn recv(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let process: LuaUserDataRef<LuaProcess> = request.get(2)?;
    let delimiter: Option<LuaString> = request.get("upto")?;
    let n: Option<usize> = request.get("n")?;

    let until = match (delimiter, n) {
        (Some(delimiter), None) if !delimiter.as_bytes().is_empty() => Until::Delimiter(delimiter.as_bytes().to_vec()),
        (None, Some(n)) => Until::Bytes(n),
        _ => return Err(LuaError::runtime("recv: either a non empty upto or n")),
    };

    let Ok(mut reading) = process.0.reading.clone().try_lock_owned() else {
        return Err(LuaError::runtime("recv: another coroutine is reading"));
    };

    rt.host.wait(co, async move {
        loop {
            if let Some(end) = until.end(&reading.pending) {
                let rest = reading.pending.split_off(end);
                let found = std::mem::replace(&mut reading.pending, rest);

                return Answer::of(move |lua| lua.create_string(&found)?.into_lua_multi(lua));
            }

            let reading = &mut *reading;

            match reading.stdout.read_buf(&mut reading.pending).await {
                Ok(0) | Err(_) => return Answer::nothing(),
                Ok(_) => {}
            }
        }
    });

    Ok(None)
}

impl Until {
    fn end(&self, pending: &[u8]) -> Option<usize> {
        match self {
            Until::Delimiter(delimiter) => {
                let at = pending.windows(delimiter.len()).position(|window| window == delimiter.as_slice())?;

                Some(at + delimiter.len())
            }
            Until::Bytes(n) => {
                if pending.len() < *n {
                    return None;
                }

                Some(*n)
            }
        }
    }
}

pub(super) fn close(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let process: LuaUserDataRef<LuaProcess> = request.get(2)?;
    let stdin = process.0.stdin.clone();

    rt.host.wait(co, async move {
        stdin.lock().await.take();

        Answer::done()
    });

    Ok(None)
}

pub(super) fn kill(request: &LuaTable) -> LuaResult<Option<Answer>> {
    let process: LuaUserDataRef<LuaProcess> = request.get(2)?;

    let _ = process.0.child.borrow_mut().start_kill();

    Ok(Some(Answer::done()))
}
