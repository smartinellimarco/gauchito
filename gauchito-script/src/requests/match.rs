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

    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let stop = Arc::new(AtomicBool::new(false));
        let _cancel = CancelOnDrop(stop.clone());

        let best = spawn_blocking(move || fuzzy::best(&items, paths, &query, n, &stop)).await;

        let answer = match best {
            Ok((hits, total)) => Answer::Matches(hits, total),
            Err(e) => Answer::Failed(e.to_string()),
        };

        host.answer(co, answer);
    });

    Ok(None)
}

pub(super) fn hits_table(lua: &Lua, hits: Vec<fuzzy::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for hit in hits {
        let t = lua.create_table()?;

        t.set("index", hit.index + 1)?;
        t.set("positions", hit.positions)?;

        list.push(t)?;
    }

    Ok(list)
}
