use mlua::prelude::*;

use super::{Answer, Request};
use crate::{Event, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let event: LuaTable = request.at(2)?;

    request.finish()?;

    rt.host.post(Event::Posted(event));

    Ok(Some(Answer::nothing()))
}
