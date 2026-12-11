use std::cell::RefCell;
use std::sync::Arc;

use mlua::prelude::*;

pub(crate) struct LuaMatcher {
    pub(crate) items: RefCell<Arc<Vec<String>>>,
    pub(crate) paths: bool,
}

impl LuaUserData for LuaMatcher {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("len", |_, this| Ok(this.items.borrow().len()));
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("add", |_, this, items: Vec<String>| {
            Arc::make_mut(&mut this.items.borrow_mut()).extend(items);

            Ok(())
        });
    }
}
