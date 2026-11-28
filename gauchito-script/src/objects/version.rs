use mlua::prelude::*;

use gauchito_core::{Buffer, BufferId, Missing};

// Opaque on purpose: Lua compares it and nothing else, so it can become a CRDT frontier. It names
// its buffer, so a version of one is never taken for a version of another.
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

    pub(crate) fn missing(e: Missing, name: &str) -> LuaError {
        match e {
            Missing::Start => LuaError::runtime(format!("{name}: the version a buffer starts at has no batch")),
            Missing::Forgotten => LuaError::runtime(format!("{name}: that version was forgotten")),
        }
    }
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaVersion>| {
            Ok(this.buf == other.buf && this.n == other.n)
        });
    }
}
