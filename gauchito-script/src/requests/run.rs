use std::process::{Output, Stdio};

use mlua::prelude::*;
use tokio::io::AsyncWriteExt;

use super::Request;
use crate::objects::Text;
use crate::program::Program;
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let mut program = Program::of(request)?;
    let input = match request.field::<LuaValue>("input")? {
        LuaNil => None,
        value => Some(Text::read(value, "run: input")?),
    };

    request.finish()?;

    let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };

    program.command.stdin(stdin).stderr(Stdio::piped());

    let mut child = match program.start() {
        Ok(child) => child,
        Err(e) => return Ok(Some(Answer::failed(e))),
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
