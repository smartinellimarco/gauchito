use mlua::prelude::*;
use tokio::task::spawn_blocking;

use super::Answer;
use crate::ScriptRuntime;

// The properties that apply to `path` as written, values lowercased as the spec reads them; which one
// wins over what the file already uses is the config's call.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;

    rt.host.wait(co, async move {
        let found =
            spawn_blocking(move || properties(&path)).await.expect("the work on a blocking thread never panics");

        match found {
            Ok(properties) => Answer::table(move |lua| properties_table(lua, properties)),
            Err(e) => Answer::failed(e.to_string()),
        }
    });

    Ok(None)
}

// Runs on a blocking thread.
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
