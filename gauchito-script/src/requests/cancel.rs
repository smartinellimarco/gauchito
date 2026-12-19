use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let target: LuaThread = request.get(2)?;

    if co == target {
        return Err(LuaError::runtime("cancel: a coroutine can't cancel itself"));
    }

    if rt.host.inbox.reads(&target) {
        rt.host.inbox.take_reader();
    }

    rt.host.scheduler.end(&target, Ok(()))?;

    Ok(Some(Answer::nothing()))
}
