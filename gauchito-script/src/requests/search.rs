use gauchito_core::search;
use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::LuaBuffer;

// The worker gets a clone of the rope, which costs a pointer, so typing goes on meanwhile.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let buf: LuaUserDataRef<LuaBuffer> = request.get(2)?;
    let pattern: String = request.get(3)?;
    let from: Option<usize> = request.get(4)?;
    let to: Option<usize> = request.get(5)?;

    let (rope, from, to) = {
        let buf = buf.0.borrow();
        let len = buf.text().len();
        let to = match to {
            Some(to) => to.min(len),
            None => len,
        };
        let to = LuaBuffer::boundary(&buf, to)?;
        let from = match from {
            Some(from) => from.min(to),
            None => 0,
        };
        let from = LuaBuffer::boundary(&buf, from)?;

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
