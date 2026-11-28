use std::path::Path;

use mlua::prelude::*;
use ropey::Rope;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};
use gauchito_core::text_from_utf8;

use super::Answer;
use crate::ScriptRuntime;

// With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let buffer: Option<bool> = request.get("buffer")?;
    let buffer = buffer == Some(true);

    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let answer = if buffer {
            let opened = spawn_blocking(move || open(&path)).await;

            match opened {
                Ok(Ok((text, stamp))) => Answer::Opened(text, stamp),
                Ok(Err(e)) => Answer::Failed(e.to_string()),
                Err(e) => Answer::Failed(e.to_string()),
            }
        } else {
            let read = spawn_blocking(move || read(&path)).await;

            match read {
                Ok(Ok((bytes, stamp))) => Answer::Read(bytes, stamp),
                Ok(Err(e)) => Answer::Failed(e.to_string()),
                Err(e) => Answer::Failed(e.to_string()),
            }
        };

        host.answer(co, answer);
    });

    Ok(None)
}

// Runs on a blocking thread.
fn read(path: &str) -> anyhow::Result<(Vec<u8>, Stamp)> {
    let real = disk::resolve(Path::new(path))?;

    disk::locked(&real, || disk::read(&real))
}

// Runs on a blocking thread.
fn open(path: &str) -> anyhow::Result<(Rope, Stamp)> {
    let (bytes, stamp) = read(path)?;
    let text = text_from_utf8(&bytes)?;

    Ok((text, stamp))
}
