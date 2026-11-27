use mlua::prelude::*;

use super::{Answer, nothing};
use crate::{Event, ScriptRuntime};

// Queues the event for whoever reads input, and goes on at once.
pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    rt.host.queue.borrow_mut().push_back(Event::Posted(request.get(2)?));
    rt.host.deliver();

    Ok(Some(nothing()))
}
