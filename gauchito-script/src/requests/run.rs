use std::process::{Output, Stdio};

use mlua::prelude::*;
use tokio::io::AsyncWriteExt;

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::Text;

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
        .kill_on_drop(true);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    crate::ports::environment(&mut command, request)?;

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            rt.host.scheduler.answer(co, Answer::failed(format!("{program}: {e}")));

            return Ok(None);
        }
    };

    let stdin = child.stdin.take();

    rt.host.scheduler.wait(co, async move {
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

        match output {
            Ok(output) => Answer::table(move |lua| output_table(lua, output)),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

fn output_table(lua: &Lua, output: Output) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set("code", output.status.code())?;
    t.set("stdout", lua.create_string(&output.stdout)?)?;
    t.set("stderr", lua.create_string(&output.stderr)?)?;

    Ok(t)
}
