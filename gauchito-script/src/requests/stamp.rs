use mlua::prelude::*;

use gauchito_core::disk::Stamp;

use super::Answer;

// Opaque like the version: Lua compares it and nothing else. A file that isn't there is false.
pub(super) struct LuaStamp(pub(super) Stamp);

impl LuaUserData for LuaStamp {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaStamp>| Ok(this.0 == other.0));
    }
}

pub(super) fn answer(stamp: Option<Stamp>) -> Answer {
    match stamp {
        Some(stamp) => Answer::value(LuaStamp(stamp)),
        None => Answer::value(false),
    }
}

pub(crate) fn stamp_of(value: LuaValue, what: &str) -> LuaResult<Option<Stamp>> {
    match value {
        LuaValue::Boolean(false) => Ok(None),
        LuaValue::UserData(ud) if ud.is::<LuaStamp>() => Ok(Some(ud.borrow::<LuaStamp>()?.0)),
        _ => Err(LuaError::runtime(format!("{what} must be a stamp or false"))),
    }
}
