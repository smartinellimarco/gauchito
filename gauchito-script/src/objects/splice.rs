use mlua::prelude::*;

use gauchito_core::Splice;

pub(crate) struct LuaSplice(pub(crate) Splice);

impl LuaUserData for LuaSplice {}
