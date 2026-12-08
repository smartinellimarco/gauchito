use std::path::{Path, PathBuf};

use mlua::prelude::*;
use tokio::task::spawn_blocking;

use gauchito_core::disk;

use super::Answer;
use crate::ScriptRuntime;

pub(super) fn mkdir(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let parents = parents(request)?;

    finish(rt, co, move || disk::create_folder(&disk::locate(Path::new(&path))?, parents));

    Ok(None)
}

pub(super) fn rename(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let (from, to) = pair(request)?;
    let parents = parents(request)?;

    finish(rt, co, move || disk::rename(&disk::locate(&from)?, &disk::locate(&to)?, parents));

    Ok(None)
}

pub(super) fn copy(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let (from, to) = pair(request)?;
    let parents = parents(request)?;

    finish(rt, co, move || disk::copy(&disk::locate(&from)?, &disk::locate(&to)?, parents));

    Ok(None)
}

pub(super) fn remove(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    finish(rt, co, move || disk::remove(&disk::locate(Path::new(&path))?));

    Ok(None)
}

fn pair(request: &LuaTable) -> LuaResult<(PathBuf, PathBuf)> {
    let from: String = request.get(2)?;
    let to: String = request.get(3)?;

    Ok((PathBuf::from(from), PathBuf::from(to)))
}

fn parents(request: &LuaTable) -> LuaResult<bool> {
    let parents: Option<bool> = request.get("parents")?;

    Ok(parents == Some(true))
}

// Never cancelled, as a write: a copy stopped halfway leaves half a folder.
fn finish(rt: &ScriptRuntime, co: LuaThread, work: impl FnOnce() -> anyhow::Result<()> + Send + 'static) {
    let host = rt.host.clone();

    host.writing.set(host.writing.get() + 1);

    tokio::task::spawn_local(async move {
        let done = spawn_blocking(work).await;

        host.writing.set(host.writing.get() - 1);

        let answer = match done {
            Ok(Ok(())) => Answer::done(),
            Ok(Err(e)) => Answer::failed(e.to_string()),
            Err(e) => Answer::failed(e.to_string()),
        };

        host.answer(co, answer);
        host.recheck();
    });
}
