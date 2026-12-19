use mlua::prelude::*;

use super::Request;
use crate::{Answer, Event, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let event: LuaTable = request.at(2)?;

    request.finish()?;

    rt.host.post(Event::Posted(event));

    Ok(Some(Answer::nothing()))
}
