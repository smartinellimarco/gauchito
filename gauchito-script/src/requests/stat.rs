use std::path::Path;

use gauchito_core::disk::{self, Stamp};
use mlua::prelude::*;

use super::{Answer, stamp};
use crate::ScriptRuntime;

// Under the folder's lock, so it never answers in the middle of a write.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.work(co, move |_| stat(&path), stamp::answer);

    Ok(None)
}

// Runs on a blocking thread.
fn stat(path: &str) -> anyhow::Result<Option<Stamp>> {
    let real = disk::resolve(Path::new(path))?;

    disk::locked(&real, || disk::stamp(&real))
}
