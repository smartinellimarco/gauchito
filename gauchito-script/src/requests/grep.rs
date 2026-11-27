use std::path::Path;
use std::sync::atomic::AtomicBool;

use mlua::prelude::*;

use gauchito_core::disk;

use super::walk::filter_of;
use super::worker::{answer_later, cancellable};
use super::{Answer, failed, flag};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let pattern: String = request.get(3)?;
    let filter = filter_of(request)?;
    let skip_binary = flag(request, "skip_binary")?;

    answer_later(rt, co, async move {
        let grep = move |c: &AtomicBool| disk::grep(Path::new(&dir), &pattern, filter, skip_binary, c);
        match cancellable(grep).await {
            Ok(hits) => Box::new(move |lua: &Lua| lines_table(lua, hits)?.into_lua_multi(lua)),
            Err(e) => failed(e),
        }
    });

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
