use mlua::prelude::*;

use gauchito_core::Buffer;

use super::equal;

#[derive(PartialEq)]
pub(crate) struct LuaVersion {
    pub(crate) buf: u64,
    pub(crate) n: u64,
}

impl LuaVersion {
    pub(crate) fn number(buf: &Buffer, version: &LuaVersion, name: &str) -> LuaResult<u64> {
        if version.buf != buf.replica() {
            return Err(LuaError::runtime(format!("{name}: a version of another buffer")));
        }

        Ok(version.n)
    }
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_function(LuaMetaMethod::Eq, equal::<LuaVersion>);
    }
}
