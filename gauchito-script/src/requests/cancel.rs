use mlua::prelude::*;

use super::{Answer, Request};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let target: LuaThread = request.at(2)?;

    request.finish()?;

    if co == target {
        return Err(LuaError::runtime("cancel: a coroutine can't cancel itself"));
    }

    rt.host.scheduler.end(&target, Ok(()))?;

    Ok(Some(Answer::nothing()))
}
