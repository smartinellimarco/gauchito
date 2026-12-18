use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;

use super::{Answer, stamp};
use crate::ScriptRuntime;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.work(co, move |_| disk::stamp(Path::new(&path)), stamp::answer);

    Ok(None)
}
