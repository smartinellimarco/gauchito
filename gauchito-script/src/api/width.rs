use mlua::prelude::*;

use crate::api::clusters;

pub(super) fn function(lua: &Lua) -> LuaResult<LuaFunction> {
    lua.create_function(|lua, text: LuaString| Ok(gauchito_ui::width(&text.to_string_lossy(), clusters(lua))))
}
