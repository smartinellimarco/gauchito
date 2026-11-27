mod columns;
mod edits;
mod marks;
mod motions;
mod queries;
mod text;

use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::Buffer;

use edits::LuaVersion;

pub(crate) use text::text_of;

pub(super) fn table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set(
        "new",
        lua.create_function(|_, bytes: Option<LuaString>| {
            let buf = match bytes {
                Some(bytes) => Buffer::from_utf8(&bytes.as_bytes()),
                None => Ok(Buffer::new()),
            };

            Ok(match buf {
                Ok(buf) => (Some(LuaBuffer(Rc::new(RefCell::new(buf)))), None),
                Err(e) => (None, Some(e.to_string())),
            })
        })?,
    )?;

    Ok(t)
}

#[derive(Clone)]
pub(crate) struct LuaBuffer(pub(crate) Rc<RefCell<Buffer>>);

impl LuaUserData for LuaBuffer {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("id", |_, this| Ok(this.0.borrow().id.0));

        fields.add_field_method_get("version", |_, this| {
            let buf = this.0.borrow();

            Ok(LuaVersion { buf: buf.id, n: buf.version() })
        });
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        queries::add(methods);
        motions::add(methods);
        columns::add(methods);
        edits::add(methods);
        marks::add(methods);
    }
}

// Ropey 2 panics on offsets inside a char; a script gets a Lua error instead.
pub(crate) fn boundary(buf: &Buffer, pos: usize) -> LuaResult<usize> {
    if pos <= buf.text().len() && buf.text().is_char_boundary(pos) {
        Ok(pos)
    } else {
        Err(LuaError::runtime(format!("position {pos} is not a char boundary")))
    }
}
