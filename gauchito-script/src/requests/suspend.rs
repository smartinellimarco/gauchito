use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime) -> LuaResult<Option<Answer>> {
    let mut screen = rt.host.screen("suspend")?;

    screen.suspend().map_err(LuaError::external)?;

    Ok(Some(Answer::nothing()))
}
