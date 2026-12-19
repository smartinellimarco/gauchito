use std::time::Duration;

use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let ms: u64 = request.get(2)?;

    rt.host.scheduler.wait(co, async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;

        Answer::nothing()
    });

    Ok(None)
}
