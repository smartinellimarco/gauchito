use std::path::{Path, PathBuf};

use gauchito_core::disk::{self, Expected};
use mlua::prelude::*;

use super::Answer;
use super::stamp::{self, stamp_of};
use crate::ScriptRuntime;
use crate::objects::Text;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let text = Text::read(request.get(3)?, "write")?;
    let expected = expected_of(request)?;
    let parents: Option<bool> = request.get("parents")?;
    let parents = parents == Some(true);

    let real = PathBuf::from(&path);

    rt.host.write(
        co,
        move || disk::resolve(&real).ok().and_then(|real| disk::works_in(&real)).into_iter().collect(),
        move || disk::save(Path::new(&path), &text.chunks(), expected, parents),
        |stamp| stamp::answer(Some(stamp)),
    );

    Ok(None)
}

fn expected_of(request: &LuaTable) -> LuaResult<Expected> {
    let force: Option<bool> = request.get("force")?;
    let expected: LuaValue = request.get("expected")?;

    if force == Some(true) {
        return Ok(Expected::Anything);
    }

    if expected.is_nil() {
        return Err(LuaError::runtime("write: needs expected, or force = true"));
    }

    match stamp_of(expected, "write: expected")? {
        Some(stamp) => Ok(Expected::Stamp(stamp)),
        None => Ok(Expected::Nothing),
    }
}

impl ScriptRuntime {
    pub async fn writes_done(&self) {
        while self.host.files.writing() {
            self.woken().await;
        }
    }
}
