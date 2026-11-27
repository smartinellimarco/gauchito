use mlua::prelude::*;

// Only the clock of os: the rest of it is the host's to decide.
pub(super) fn table(lua: &Lua, os: LuaTable) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    for name in ["time", "clock", "date"] {
        t.set(name, os.get::<LuaFunction>(name)?)?;
    }

    Ok(t)
}
