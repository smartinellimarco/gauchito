use mlua::prelude::*;

use gauchito_core::fuzzy;

use super::worker::{answer_later, cancellable};
use super::{Answer, failed};
use crate::ScriptRuntime;
use crate::objects::LuaMatcher;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let matcher: LuaUserDataRef<LuaMatcher> = request.get(2)?;
    let query: String = request.get(3)?;
    let n: usize = request.get(4)?;
    let (items, paths) = (matcher.items.clone(), matcher.paths);

    answer_later(rt, co, async move {
        match cancellable(move |c| Ok(fuzzy::best(&items, paths, &query, n, c))).await {
            Ok((hits, total)) => Box::new(move |lua: &Lua| (hits_table(lua, hits)?, total).into_lua_multi(lua)),
            Err(e) => failed(e),
        }
    });

    Ok(None)
}

fn hits_table(lua: &Lua, hits: Vec<fuzzy::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for hit in hits {
        let t = lua.create_table()?;
        t.set("index", hit.index + 1)?;
        t.set("positions", hit.positions)?;
        list.push(t)?;
    }
    Ok(list)
}
