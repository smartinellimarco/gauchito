use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;

use super::Request;
use crate::objects::LuaStamp;
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;

    request.finish()?;

    rt.host.work(co, move |_| disk::stamp(Path::new(&path)), LuaStamp::answer);

    Ok(None)
}
