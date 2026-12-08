use std::path::Path;

use mlua::prelude::*;
use ropey::Rope;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};
use gauchito_core::{Buffer, text_from_utf8};

use super::Answer;
use super::stamp::LuaStamp;
use crate::ScriptRuntime;
use crate::objects::LuaBuffer;

// With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let buffer: Option<bool> = request.get("buffer")?;
    let buffer = buffer == Some(true);

    rt.host.wait(co, async move {
        if buffer {
            let opened = spawn_blocking(move || open(&path)).await.expect("the work on a blocking thread never panics");

            return match opened {
                Ok((text, stamp)) => Answer::value((LuaBuffer::new(Buffer::from_rope(text)), LuaStamp(stamp))),
                Err(e) => Answer::failed(e.to_string()),
            };
        }

        let read = spawn_blocking(move || read(&path)).await.expect("the work on a blocking thread never panics");

        match read {
            Ok((bytes, stamp)) => {
                Answer::of(move |lua| (lua.create_string(&bytes)?, LuaStamp(stamp)).into_lua_multi(lua))
            }
            Err(e) => Answer::failed(e.to_string()),
        }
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
