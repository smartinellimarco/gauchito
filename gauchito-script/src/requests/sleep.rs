use std::time::Duration;

use mlua::prelude::*;

use super::Request;
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let ms: u64 = request.at(2)?;

    request.finish()?;

    rt.host.scheduler.wait(co, async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;

        Answer::nothing()
    });

    Ok(None)
}
