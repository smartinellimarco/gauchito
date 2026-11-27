use mlua::prelude::*;

use gauchito_core::marks::Namespace;

// A namespace for Lua: when the collector takes it, its marks go from every buffer.
pub(crate) struct LuaNamespace(pub(crate) Namespace);

impl LuaUserData for LuaNamespace {}

pub(super) fn function(lua: &Lua) -> LuaResult<LuaFunction> {
    lua.create_function(|_, ()| Ok(LuaNamespace(Namespace::new())))
}
