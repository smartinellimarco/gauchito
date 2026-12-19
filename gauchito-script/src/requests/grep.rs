use gauchito_core::disk;
use mlua::prelude::*;
use std::path::Path;
use tokio::sync::mpsc;

use super::Request;
use super::walk::filter_of;
use crate::host::on_worker;
use crate::ports::{Found, LuaPort};
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let dir: String = request.at(2)?;
    let pattern: String = request.at(3)?;
    let filter = filter_of(request)?;
    let skip_binary = request.flag("skip_binary")?;

    request.finish()?;

    rt.host.work(
        co,
        move |_| disk::Grep::new(Path::new(&dir), &pattern, filter, skip_binary),
        |grep| {
            let (sender, hits) = mpsc::unbounded_channel();
            let searching = on_worker(move |stop| {
                grep.run(stop, |hit| {
                    let _ = sender.send(hit);
                });

                Ok(())
            });

            Answer::value(LuaPort::new(Found::new(searching, hits, lines_table)))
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
