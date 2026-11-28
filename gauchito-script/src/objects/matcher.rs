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
