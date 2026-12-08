use mlua::prelude::*;

use super::Answer;
use crate::{Event, ScriptRuntime};

// Queues the event for whoever reads input, and goes on at once.
pub(super) fn ask(rt: &ScriptRuntime, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let event: LuaTable = request.get(2)?;

    rt.host.post(Event::Posted(event));

    Ok(Some(Answer::nothing()))
}
