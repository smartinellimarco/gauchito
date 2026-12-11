use gauchito_core::search;
use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::LuaBuffer;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let buf: LuaUserDataRef<LuaBuffer> = request.get(2)?;
    let pattern: String = request.get(3)?;
    let from: Option<usize> = request.get(4)?;
    let to: Option<usize> = request.get(5)?;

    let (rope, from, to) = {
        let buf = buf.0.borrow();
        let (from, to) = LuaBuffer::range(&buf, from.unwrap_or(0), to.unwrap_or(buf.text().len()), "search")?;

        (buf.text().clone(), from, to)
    };

    rt.host.work(
        co,
        move |stop| search::search(&rope, &pattern, from, to, stop),
        |spans| Answer::table(move |lua| spans_table(lua, spans)),
    );

    Ok(None)
}

fn spans_table(lua: &Lua, spans: Vec<(usize, usize)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for (from, to) in spans {
        let t = lua.create_table()?;

        t.set("from", from)?;
        t.set("to", to)?;

        list.push(t)?;
    }

    Ok(list)
}
