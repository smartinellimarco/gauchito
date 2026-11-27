use mlua::prelude::*;

use gauchito_ui::{byte_at, column_of};

use super::{LuaBuffer, boundary};
use crate::api::{clusters, tab_width};

pub(super) fn add<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
        let buf = this.0.borrow();
        let pos = boundary(&buf, pos)?;

        Ok(column_of(&buf.text().slice(..), pos, tab_width(tw)?, clusters(lua)))
    });
    methods.add_method("byte_of", |lua, this, (line, col, tw): (usize, usize, usize)| {
        let buf = this.0.borrow();

        Ok(byte_at(&buf.text().slice(..), line, col, tab_width(tw)?, clusters(lua)))
    });
}
