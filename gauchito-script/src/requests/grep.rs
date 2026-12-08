use gauchito_core::disk;
use mlua::prelude::*;
use std::path::Path;

use super::Answer;
use super::walk::filter_of;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let pattern: String = request.get(3)?;
    let filter = filter_of(request)?;
    let skip_binary: Option<bool> = request.get("skip_binary")?;
    let skip_binary = skip_binary == Some(true);

    rt.host.work(
        co,
        move |stop| disk::grep(Path::new(&dir), &pattern, filter, skip_binary, stop),
        |hits| Answer::table(move |lua| lines_table(lua, hits)),
    );

    Ok(None)
}

fn lines_table(lua: &Lua, hits: Vec<disk::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for hit in hits {
        let t = lua.create_table()?;

        t.set("path", hit.path)?;
        t.set("line", hit.line)?;
        t.set("column", hit.column)?;
        t.set("text", hit.text)?;

        list.push(t)?;
    }

    Ok(list)
}
