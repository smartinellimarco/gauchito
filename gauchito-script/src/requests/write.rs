use std::path::Path;

use gauchito_core::disk::{self, Stamp};
use mlua::prelude::*;

use super::Answer;
use super::stamp::{self, stamp_of};
use crate::ScriptRuntime;
use crate::objects::Text;

// Never cancelled: stopping halfway is the half-written file this exists to prevent.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let text = Text::read(request.get(3)?, "write")?;
    let force: Option<bool> = request.get("force")?;
    let force = force == Some(true);
    let parents: Option<bool> = request.get("parents")?;
    let parents = parents == Some(true);

    let expected: LuaValue = request.get("expected")?;

    if expected.is_nil() && !force {
        return Err(LuaError::runtime("write: needs expected, or force = true"));
    }

    let mut known = None;

    if !expected.is_nil() {
        known = stamp_of(expected, "write: expected")?;
    }

    rt.host.write(co, move || write(&path, &text, known, force, parents), |stamp| stamp::answer(Some(stamp)));

    Ok(None)
}

// Runs on a blocking thread.
fn write(path: &str, text: &Text, expected: Option<Stamp>, force: bool, parents: bool) -> anyhow::Result<Stamp> {
    let real = disk::resolve(Path::new(path))?;

    if parents {
        disk::make_folder(&real)?;
    }

    disk::locked(&real, || disk::save(&real, &text.chunks(), expected, force))
}

impl ScriptRuntime {
    pub async fn writes_done(&self) {
        while self.host.files.writing() {
            self.woken().await;
        }
    }
}
