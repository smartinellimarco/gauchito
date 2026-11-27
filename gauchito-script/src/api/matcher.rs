use std::sync::Arc;

use mlua::prelude::*;

// The items live in the host, so a big list crosses into Rust once and never on each key.
pub(crate) struct LuaMatcher {
    pub(crate) items: Arc<Vec<String>>,
    pub(crate) paths: bool,
}

impl LuaUserData for LuaMatcher {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("len", |_, this| Ok(this.items.len()));
    }
}

pub(super) fn table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set(
        "new",
        lua.create_function(|_, (items, opts): (Vec<String>, Option<LuaTable>)| {
            let paths = match opts {
                Some(opts) => opts.get::<Option<bool>>("paths")?.unwrap_or(false),
                None => false,
            };
            Ok(LuaMatcher { items: Arc::new(items), paths })
        })?,
    )?;
    Ok(t)
}
