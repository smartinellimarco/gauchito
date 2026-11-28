use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::search;

use super::Answer;
use super::cancel_on_drop::CancelOnDrop;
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

    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let stop = Arc::new(AtomicBool::new(false));
        let _cancel = CancelOnDrop(stop.clone());

        let found = spawn_blocking(move || search::search(&rope, &pattern, from, to, &stop)).await;

        let answer = match found {
            Ok(Ok(spans)) => Answer::Spans(spans),
            Ok(Err(e)) => Answer::Failed(e.to_string()),
            Err(e) => Answer::Failed(e.to_string()),
        };

        host.answer(co, answer);
    });

    Ok(None)
}

pub(super) fn spans_table(lua: &Lua, spans: Vec<(usize, usize)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for (from, to) in spans {
        let t = lua.create_table()?;

        t.set("from", from)?;
        t.set("to", to)?;

        list.push(t)?;
    }

    Ok(list)
}
