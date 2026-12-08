use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::fuzzy;

use super::Answer;
use super::cancel_on_drop::CancelOnDrop;
use crate::ScriptRuntime;
use crate::objects::LuaMatcher;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let matcher: LuaUserDataRef<LuaMatcher> = request.get(2)?;
    let query: String = request.get(3)?;
    let n: usize = request.get(4)?;

    let items = matcher.items.clone();
    let paths = matcher.paths;

    rt.host.wait(co, async move {
        let stop = Arc::new(AtomicBool::new(false));
        let _cancel = CancelOnDrop(stop.clone());

        let (hits, total) = spawn_blocking(move || fuzzy::best(&items, paths, &query, n, &stop))
            .await
            .expect("the work on a blocking thread never panics");

        Answer::of(move |lua| (hits_table(lua, hits)?, total).into_lua_multi(lua))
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
