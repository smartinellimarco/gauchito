use mlua::prelude::*;
use ropey::RopeSlice;

use gauchito_core::movement::{
    move_doc_end, move_first_non_whitespace, move_left, move_left_inline, move_line_end, move_line_start, move_right,
    move_right_inline,
};

use super::{LuaBuffer, boundary};

pub(super) fn add<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    add_kernel(methods, "left", move_left);
    add_kernel(methods, "right", move_right);
    add_kernel(methods, "left_inline", move_left_inline);
    add_kernel(methods, "right_inline", move_right_inline);
    add_kernel(methods, "line_start_of", move_line_start);
    add_kernel(methods, "line_end_of", move_line_end);
    add_kernel(methods, "first_non_ws", move_first_non_whitespace);
    methods.add_method("doc_end", |_, this, ()| Ok(move_doc_end(&this.0.borrow().text().slice(..), 0)));
}

fn add_kernel<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M, name: &str, kernel: fn(&RopeSlice, usize) -> usize) {
    methods.add_method(name, move |_, this, pos: usize| {
        let buf = this.0.borrow();

        Ok(kernel(&buf.text().slice(..), boundary(&buf, pos)?))
    });
}
