use std::rc::Rc;

use mlua::prelude::*;

use crate::Host;

pub(super) fn function(lua: &Lua, host: Rc<Host>) -> LuaResult<LuaFunction> {
    lua.create_function(move |_, on: bool| host.screen("mouse")?.mouse(on).map_err(LuaError::external))
}
