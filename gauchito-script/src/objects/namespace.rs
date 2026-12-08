use mlua::prelude::*;

use gauchito_core::marks::Namespace;

pub(crate) struct LuaNamespace(pub(crate) Namespace);

impl LuaUserData for LuaNamespace {}
