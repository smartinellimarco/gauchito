use std::time::Duration;

use mlua::prelude::*;

use super::{Answer, nothing};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let ms: u64 = request.get(2)?;
    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        host.answer(co, nothing());
    });

    Ok(None)
}
