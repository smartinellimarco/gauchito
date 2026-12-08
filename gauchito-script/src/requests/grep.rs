use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::disk;

use super::Answer;
use super::cancel_on_drop::CancelOnDrop;
use super::walk::filter_of;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let pattern: String = request.get(3)?;
    let filter = filter_of(request)?;
    let skip_binary: Option<bool> = request.get("skip_binary")?;
    let skip_binary = skip_binary == Some(true);

    rt.host.wait(co, async move {
        let stop = Arc::new(AtomicBool::new(false));
        let _cancel = CancelOnDrop(stop.clone());

        let found = spawn_blocking(move || disk::grep(Path::new(&dir), &pattern, filter, skip_binary, &stop))
            .await
            .expect("the work on a blocking thread never panics");

        match found {
            Ok(hits) => Answer::table(move |lua| lines_table(lua, hits)),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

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
