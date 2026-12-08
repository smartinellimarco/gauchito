use std::path::Path;

use gauchito_core::disk::{self, Stamp};
use mlua::prelude::*;

use super::{Answer, stamp};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.work(co, move |_| stat(&path), stamp::answer);

    Ok(None)
}

fn stat(path: &str) -> anyhow::Result<Option<Stamp>> {
    let real = disk::resolve(Path::new(path))?;

    disk::locked(&real, || disk::stamp(&real))
}
