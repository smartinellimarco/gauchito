use std::path::PathBuf;

use gauchito_core::disk;
use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn mkdir(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path = path(request, 2)?;
    let parents = parents(request)?;

    finish(rt, co, vec![path.clone()], move || disk::create_folder(&path, parents));

    Ok(None)
}

pub(super) fn rename(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let (from, to) = (path(request, 2)?, path(request, 3)?);
    let parents = parents(request)?;

    finish(rt, co, vec![from.clone(), to.clone()], move || disk::rename(&from, &to, parents));

    Ok(None)
}

pub(super) fn copy(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let (from, to) = (path(request, 2)?, path(request, 3)?);
    let parents = parents(request)?;

    finish(rt, co, vec![to.clone()], move || disk::copy(&from, &to, parents));

    Ok(None)
}

pub(super) fn remove(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path = path(request, 2)?;

    finish(rt, co, vec![path.clone()], move || disk::remove(&path));

    Ok(None)
}

fn path(request: &LuaTable, at: usize) -> LuaResult<PathBuf> {
    let path: String = request.get(at)?;

    Ok(PathBuf::from(path))
}

fn parents(request: &LuaTable) -> LuaResult<bool> {
    let parents: Option<bool> = request.get("parents")?;

    Ok(parents == Some(true))
}

fn finish(
    rt: &ScriptRuntime,
    co: LuaThread,
    writes: Vec<PathBuf>,
    work: impl FnOnce() -> anyhow::Result<()> + Send + 'static,
) {
    let folders = move || writes.iter().filter_map(|path| disk::works_in(path)).collect();

    rt.host.write(co, folders, work, |()| Answer::done());
}
