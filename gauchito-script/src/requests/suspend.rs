use mlua::prelude::*;

use super::{Answer, Request};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, _co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    request.finish()?;

    let mut screen = rt.host.screen("suspend")?;

    screen.suspend().map_err(LuaError::external)?;

    Ok(Some(Answer::nothing()))
}
