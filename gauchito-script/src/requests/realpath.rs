use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;

use super::Request;
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;

    request.finish()?;

    rt.host.work(
        co,
        move |_| disk::resolve(Path::new(&path)),
        |real| Answer::value(real.to_string_lossy().into_owned()),
    );

    Ok(None)
}
