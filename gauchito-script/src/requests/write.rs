use std::path::{Path, PathBuf};

use gauchito_core::disk::{self, Expected};
use mlua::prelude::*;

use super::stamp::{self, stamp_of};
use super::{Answer, Request};
use crate::ScriptRuntime;
use crate::objects::Text;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;
    let text = Text::read(request.at(3)?, "write")?;
    let expected = expected_of(request)?;
    let parents = request.flag("parents")?;

    request.finish()?;

    let real = PathBuf::from(&path);

    rt.host.write(
        co,
        move || disk::resolve(&real).ok().and_then(|real| disk::works_in(&real)).into_iter().collect(),
        move || disk::save(Path::new(&path), &text.chunks(), expected, parents),
        |stamp| stamp::answer(Some(stamp)),
    );

    Ok(None)
}

fn expected_of(request: &Request) -> LuaResult<Expected> {
    let force = request.flag("force")?;
    let expected: LuaValue = request.field("expected")?;

    if force {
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
