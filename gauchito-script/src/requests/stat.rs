use std::path::Path;

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};

use super::Answer;
use crate::ScriptRuntime;

// Under the folder's lock, so it never answers in the middle of a write.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let stamp = spawn_blocking(move || stat(&path)).await;

        let answer = match stamp {
            Ok(Ok(stamp)) => Answer::Stamp(stamp),
            Ok(Err(e)) => Answer::Failed(e.to_string()),
            Err(e) => Answer::Failed(e.to_string()),
        };

        host.answer(co, answer);
    });

    Ok(None)
}

// Runs on a blocking thread.
fn stat(path: &str) -> anyhow::Result<Option<Stamp>> {
    let real = disk::resolve(Path::new(path))?;

    disk::locked(&real, || disk::stamp(&real))
}
