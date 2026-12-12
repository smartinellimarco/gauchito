use mlua::prelude::*;

use gauchito_core::{Buffer, BufferId};

pub(crate) struct LuaVersion {
    pub(crate) buf: BufferId,
    pub(crate) n: u64,
}

impl LuaVersion {
    pub(crate) fn number(buf: &Buffer, version: &LuaVersion, name: &str) -> LuaResult<u64> {
        if version.buf != buf.id {
            return Err(LuaError::runtime(format!("{name}: a version of another buffer")));
        }

        Ok(version.n)
    }
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaVersion>| {
            Ok(this.buf == other.buf && this.n == other.n)
        });
    }
}
