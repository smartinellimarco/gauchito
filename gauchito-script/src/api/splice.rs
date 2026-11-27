use mlua::prelude::*;

use gauchito_core::Splice;

pub(super) fn table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set(
        "new",
        lua.create_function(|_, (p, q, text): (usize, usize, String)| {
            if p > q {
                return Err(LuaError::runtime(format!("splice.new: p ({p}) must be <= q ({q})")));
            }

            Ok(LuaSplice(Splice::new(p, q, text)))
        })?,
    )?;

    Ok(t)
}

pub(crate) struct LuaSplice(pub(crate) Splice);

impl LuaUserData for LuaSplice {}
