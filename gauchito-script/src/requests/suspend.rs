use mlua::prelude::*;

use super::{Answer, nothing};
use crate::ScriptRuntime;

// Nothing else runs while the process is stopped, so this answers in place.
pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
    rt.host.screen("suspend")?.suspend().map_err(LuaError::external)?;

    Ok(Some(nothing()))
}
