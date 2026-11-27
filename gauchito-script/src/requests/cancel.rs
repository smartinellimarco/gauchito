use mlua::prelude::*;

use super::{Answer, nothing};
use crate::ScriptRuntime;

// Stops what the target waits on and closes it. An answer already queued for it is dropped when its
// turn comes, and a save goes on: a file is never left half written.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let target: LuaThread = request.get(2)?;

    if co == target {
        return Err(LuaError::runtime("cancel: a coroutine can't cancel itself"));
    }

    rt.host.stop_waiting(&target);

    let library: LuaTable = rt.lua.globals().get("coroutine")?;
    let close: LuaFunction = library.get("close")?;
    close.call::<LuaMultiValue>(&target)?;

    if rt.host.main.borrow().as_ref() == Some(&target) {
        rt.host.done.set(true);
    }

    Ok(Some(nothing()))
}
