use super::{Answer, Request};
use crate::ScriptRuntime;
use mlua::prelude::*;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;

    request.finish()?;

    rt.host.work(
        co,
        move |_| properties(&path),
        |properties| Answer::table(move |lua| properties_table(lua, properties)),
    );

    Ok(None)
}

fn properties(path: &str) -> anyhow::Result<Vec<(String, String)>> {
    let mut properties = ec4rs::properties_of(path)?;

    properties.use_fallbacks();

    let mut pairs = Vec::new();

    for (key, value) in &properties {
        let value = value.to_lowercase();

        pairs.push((key.to_string(), value.into_str().to_string()));
    }

    Ok(pairs)
}

fn properties_table(lua: &Lua, properties: Vec<(String, String)>) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    for (key, value) in properties {
        t.set(key, value)?;
    }

    Ok(t)
}
