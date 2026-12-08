use std::path::Path;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::disk;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let filter = filter_of(request)?;

    rt.host.wait(co, async move {
        let walked = spawn_blocking(move || disk::walk(Path::new(&dir), filter))
            .await
            .expect("the work on a blocking thread never panics");

        match walked {
            Ok(paths) => Answer::value(paths),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

// The options of `walk` and `grep`, which leave out nothing unless asked.
pub(super) fn filter_of(request: &LuaTable) -> LuaResult<disk::Filter> {
    let depth: Option<usize> = request.get("depth")?;
    let ignore: Option<bool> = request.get("ignore")?;
    let skip_hidden: Option<bool> = request.get("skip_hidden")?;
    let exclude: Option<Vec<String>> = request.get("exclude")?;

    let filter = disk::Filter {
        depth,
        ignore: ignore == Some(true),
        skip_hidden: skip_hidden == Some(true),
        exclude: exclude.unwrap_or_default(),
    };

    Ok(filter)
}
