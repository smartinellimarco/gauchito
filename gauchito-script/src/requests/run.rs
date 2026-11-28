use std::process::Stdio;

use mlua::prelude::*;
use tokio::io::AsyncWriteExt;

use super::{Answer, failed};
use crate::ScriptRuntime;
use crate::objects::Text;

// The program and its arguments go as they are, no shell in between. A program that exits with an
// error still answers, with its code; only one that can't start fails.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let argv: Vec<String> = request.sequence_values().skip(1).collect::<LuaResult<_>>()?;
    let input = match request.get::<LuaValue>("input")? {
        LuaNil => None,
        value => Some(Text::read(value, "run: input")?),
    };
    let cwd: Option<String> = request.get("cwd")?;
    let Some((program, args)) = argv.split_first() else {
        return Err(LuaError::runtime("run: no program to run"));
    };

    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Nothing the config started outlives gau.
        .kill_on_drop(true);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            rt.host.answer(co, failed(format!("{program}: {e}")));
            return Ok(None);
        }
    };

    let host = rt.host.clone();
    let stdin = child.stdin.take();
    let waiting = co.clone();
    rt.host.work(&waiting, async move {
        // Written while the output is read, so a program that writes before it has read all of its
        // input can't stall on full pipes.
        let feed = async move {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                for chunk in input.chunks() {
                    if stdin.write_all(chunk).await.is_err() {
                        break;
                    }
                }
            }
        };
        let (_, output) = tokio::join!(feed, child.wait_with_output());
        let answer: Answer = match output {
            Ok(output) => Box::new(move |lua| {
                let t = lua.create_table()?;
                t.set("code", output.status.code())?;
                t.set("stdout", lua.create_string(&output.stdout)?)?;
                t.set("stderr", lua.create_string(&output.stderr)?)?;
                t.into_lua_multi(lua)
            }),
            Err(e) => failed(e.to_string()),
        };
        host.answer(co, answer);
    });

    Ok(None)
}
