use mlua::prelude::*;

use super::{Answer, Request};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let work: LuaFunction = request.at(2)?;

    request.finish()?;

    let started = rt.lua.create_thread(work)?;

    rt.host.scheduler.start(started.clone());

    Ok(Some(Answer::value(started)))
}
