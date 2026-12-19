use std::path::Path;

use mlua::prelude::*;

use gauchito_core::disk::{Change, TreeWatcher};

use super::{Found, LuaPort};
use crate::requests::{Request, filter_of};
use crate::{Answer, ScriptRuntime};

pub(crate) fn watch(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let dir: String = request.at(2)?;
    let filter = filter_of(request)?;

    request.finish()?;

    let (sender, changes) = tokio::sync::mpsc::unbounded_channel();

    rt.host.work(
        co,
        move |_| {
            TreeWatcher::new(Path::new(&dir), filter, move |path, change| {
                let _ = sender.send((path, change));
            })
        },
        move |watcher| {
            let watching = async move {
                drop(watcher);

                Ok(())
            };

            Answer::value(LuaPort::new(Found::new(watching, changes, changes_table)))
        },
    );

    Ok(None)
}

fn changes_table(lua: &Lua, batch: Vec<(String, Change)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for (path, change) in batch {
        let t = lua.create_table()?;
        let kind = match change {
            Change::Created => "created",
            Change::Changed => "changed",
            Change::Removed => "removed",
        };

        t.set("path", path)?;
        t.set("kind", kind)?;
        list.push(t)?;
    }

    Ok(list)
}
