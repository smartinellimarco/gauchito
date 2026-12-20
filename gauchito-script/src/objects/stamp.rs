use mlua::prelude::*;

use gauchito_core::disk::Stamp;

use super::equal;
use crate::Answer;

#[derive(PartialEq)]
pub(crate) struct LuaStamp(pub(crate) Stamp);

impl LuaUserData for LuaStamp {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_function(LuaMetaMethod::Eq, equal::<LuaStamp>);
        methods.add_meta_method(LuaMetaMethod::ToString, |_, this, ()| Ok(this.0.to_string()));
    }
}

impl LuaStamp {
    pub(crate) fn answer(stamp: Option<Stamp>) -> Answer {
        match stamp {
            Some(stamp) => Answer::value(LuaStamp(stamp)),
            None => Answer::value(false),
        }
    }

    pub(crate) fn read(value: LuaValue, what: &str) -> LuaResult<Option<Stamp>> {
        match value {
            LuaValue::Boolean(false) => Ok(None),
            LuaValue::UserData(ud) if ud.is::<LuaStamp>() => Ok(Some(ud.borrow::<LuaStamp>()?.0)),
            _ => Err(LuaError::runtime(format!("{what} must be a stamp or false"))),
        }
    }

    pub(crate) fn parse(lua: &Lua, text: String) -> LuaResult<LuaMultiValue> {
        match text.parse() {
            Ok(stamp) => LuaStamp(stamp).into_lua_multi(lua),
            Err(_) => (LuaNil, "not a stamp").into_lua_multi(lua),
        }
    }
}
