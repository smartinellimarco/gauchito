use std::path::Path;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};

use super::{Answer, stamp};
use crate::ScriptRuntime;

// Under the folder's lock, so it never answers in the middle of a write.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.wait(co, async move {
        let stamp = spawn_blocking(move || stat(&path)).await.expect("the work on a blocking thread never panics");

        match stamp {
            Ok(stamp) => stamp::answer(stamp),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

// Runs on a blocking thread.
fn stat(path: &str) -> anyhow::Result<Option<Stamp>> {
    let real = disk::resolve(Path::new(path))?;

    disk::locked(&real, || disk::stamp(&real))
}
