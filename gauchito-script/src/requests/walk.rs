use std::path::Path;

use mlua::prelude::*;

use gauchito_core::disk;

use super::worker::worker;
use super::{Answer, failed};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let filter = filter_of(request)?;
    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let answer: Answer = match worker(move || disk::walk(Path::new(&dir), filter)).await {
            Ok(paths) => Box::new(move |lua| paths.into_lua_multi(lua)),
            Err(e) => failed(e),
        };
        host.answer(co, answer);
    });

    Ok(None)
}

// The options of `walk` and `grep`, which leave out nothing unless asked.
pub(super) fn filter_of(request: &LuaTable) -> LuaResult<disk::Filter> {
    Ok(disk::Filter {
        depth: request.get("depth")?,
        ignore: request.get::<Option<bool>>("ignore")?.unwrap_or(false),
        skip_hidden: request.get::<Option<bool>>("skip_hidden")?.unwrap_or(false),
        exclude: request.get::<Option<Vec<String>>>("exclude")?.unwrap_or_default(),
    })
}
