use mlua::prelude::*;

use super::worker::worker;
use super::{Answer, failed};
use crate::ScriptRuntime;

// The properties that apply to `path` as written, values lowercased as the spec reads them; which one
// wins over what the file already uses is the config's call.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let answer: Answer = match worker(move || properties(&path)).await {
            Ok(properties) => Box::new(move |lua| {
                let t = lua.create_table()?;
                for (key, value) in properties {
                    t.set(key, value)?;
                }
                t.into_lua_multi(lua)
            }),
            Err(e) => failed(e),
        };
        host.answer(co, answer);
    });

    Ok(None)
}

fn properties(path: &str) -> anyhow::Result<Vec<(String, String)>> {
    let mut properties = ec4rs::properties_of(path)?;

    properties.use_fallbacks();

    let mut pairs = Vec::new();

    for (key, value) in &properties {
        pairs.push((key.to_string(), value.to_lowercase().into_str().to_string()));
    }

    Ok(pairs)
}
