use mlua::prelude::*;

type Make = dyn FnOnce(&Lua) -> LuaResult<LuaMultiValue>;

pub(crate) struct Answer(Box<Make>);

impl Answer {
    pub(crate) fn of(make: impl FnOnce(&Lua) -> LuaResult<LuaMultiValue> + 'static) -> Answer {
        Answer(Box::new(make))
    }

    pub(crate) fn table(make: impl FnOnce(&Lua) -> LuaResult<LuaTable> + 'static) -> Answer {
        Answer::of(move |lua| make(lua)?.into_lua_multi(lua))
    }

    pub(crate) fn value(value: impl IntoLuaMulti + 'static) -> Answer {
        Answer::of(move |lua| value.into_lua_multi(lua))
    }

    pub(crate) fn nothing() -> Answer {
        Answer::value(LuaNil)
    }

    pub(crate) fn done() -> Answer {
        Answer::value(true)
    }

    pub(crate) fn failed(message: impl Into<String>) -> Answer {
        Answer::value((LuaNil, message.into()))
    }

    pub(crate) fn into_lua(self, lua: &Lua) -> LuaResult<LuaMultiValue> {
        (self.0)(lua)
    }
}
