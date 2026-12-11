use gauchito_core::fuzzy;
use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::LuaMatcher;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let matcher: LuaUserDataRef<LuaMatcher> = request.get(2)?;
    let query: String = request.get(3)?;
    let n: usize = request.get(4)?;

    let items = matcher.items.borrow().clone();
    let paths = matcher.paths;

    rt.host.work(
        co,
        move |stop| Ok(fuzzy::best(&items, paths, &query, n, stop)),
        |(hits, total)| Answer::of(move |lua| (hits_table(lua, hits)?, total).into_lua_multi(lua)),
    );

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
