use mlua::prelude::*;

use gauchito_core::search;

use super::worker::{answer_later, cancellable};
use super::{Answer, failed};
use crate::ScriptRuntime;
use crate::objects::LuaBuffer;

// The worker gets a clone of the rope, which costs a pointer, so typing goes on meanwhile.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let buf: LuaUserDataRef<LuaBuffer> = request.get(2)?;
    let pattern: String = request.get(3)?;
    let (from, to): (Option<usize>, Option<usize>) = (request.get(4)?, request.get(5)?);
    let (rope, from, to) = {
        let buf = buf.0.borrow();
        let len = buf.text().len();
        let to = LuaBuffer::boundary(&buf, to.unwrap_or(len).min(len))?;
        let from = LuaBuffer::boundary(&buf, from.unwrap_or(0).min(to))?;
        (buf.text().clone(), from, to)
    };

    answer_later(rt, co, async move {
        match cancellable(move |c| search::search(&rope, &pattern, from, to, c)).await {
            Ok(spans) => Box::new(move |lua: &Lua| spans_table(lua, spans)?.into_lua_multi(lua)),
            Err(e) => failed(e),
        }
    });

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
