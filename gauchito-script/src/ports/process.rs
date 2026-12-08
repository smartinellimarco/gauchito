use std::cell::RefCell;
use std::fs::OpenOptions;
use std::process::Stdio;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

use super::{LuaPort, Port};
use crate::ScriptRuntime;
use crate::objects::Text;
use crate::requests::Answer;

enum Until {
    Delimiter(Vec<u8>),
    Bytes(usize),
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

struct Reading {
    stdout: ChildStdout,
    pending: Vec<u8>,
}

struct Process {
    child: RefCell<Child>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    reading: Arc<Mutex<Reading>>,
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

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return Ok(Some(Answer::failed(format!("{program}: {e}")))),
    };

    let stdin = child.stdin.take();
    let stdout = child.stdout.take().expect("spawned with a piped stdout");
    let process = Process {
        child: RefCell::new(child),
        stdin: Arc::new(Mutex::new(stdin)),
        reading: Arc::new(Mutex::new(Reading { stdout, pending: Vec::new() })),
    };

    Ok(Some(Answer::value(LuaPort::new(process))))
}

async fn write(stdin: &mut ChildStdin, text: &Text) -> Result<(), String> {
    for chunk in text.chunks() {
        stdin.write_all(chunk).await.map_err(|e| e.to_string())?;
    }

    stdin.flush().await.map_err(|e| e.to_string())
}

impl Port for Process {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        let text = Text::read(request.get(3)?, "send")?;
        let stdin = self.stdin.clone();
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

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
        let delimiter: Option<LuaString> = request.get("upto")?;
        let n: Option<usize> = request.get("n")?;

        let until = match (delimiter, n) {
            (Some(delimiter), None) if !delimiter.as_bytes().is_empty() => {
                Until::Delimiter(delimiter.as_bytes().to_vec())
            }
            (None, Some(n)) => Until::Bytes(n),
            _ => return Err(LuaError::runtime("recv: either a non empty upto or n")),
        };

        let Ok(mut reading) = self.reading.clone().try_lock_owned() else {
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

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        let stdin = self.stdin.clone();

        rt.host.wait(co, async move {
            stdin.lock().await.take();

            Answer::done()
        });

        Ok(None)
    }

    fn kill(&self) -> LuaResult<Option<Answer>> {
        let _ = self.child.borrow_mut().start_kill();

        Ok(Some(Answer::done()))
    }
}
