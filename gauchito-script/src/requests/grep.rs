use gauchito_core::disk;
use mlua::prelude::*;
use std::path::Path;

use super::Answer;
use super::walk::filter_of;
use crate::ScriptRuntime;
use crate::ports::LuaPort;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let pattern: String = request.get(3)?;
    let filter = filter_of(request)?;
    let skip_binary: Option<bool> = request.get("skip_binary")?;
    let skip_binary = skip_binary == Some(true);

    let Some(into) = LuaPort::into(request, "grep")? else {
        rt.host.work(
            co,
            move |stop| {
                let mut hits = Vec::new();

                disk::grep(Path::new(&dir), &pattern, filter, skip_binary, stop, |hit| hits.push(hit))?;

                Ok(hits)
            },
            |hits| Answer::table(move |lua| lines_table(lua, hits)),
        );

        return Ok(None);
    };
    let host = rt.host.clone();

    rt.host.stream(
        co,
        move |stop, each| disk::grep(Path::new(&dir), &pattern, filter, skip_binary, stop, each),
        move |hits: Vec<disk::Hit>| {
            let lines = Answer::table(move |lua| lines_table(lua, hits));

            into.channel().is_some_and(|channel| channel.push(&host, lines))
        },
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
