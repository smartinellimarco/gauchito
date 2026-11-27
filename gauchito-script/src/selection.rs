use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::{Buffer, Selection, Span};

use crate::buffer::{LuaBuffer, boundary};

pub(crate) fn selection_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set(
        "new",
        lua.create_function(|_, buf: LuaUserDataRef<LuaBuffer>| {
            let selection = Selection::new(&mut buf.0.borrow_mut(), 0);

            Ok(LuaSelection { buf: buf.0.clone(), selection: RefCell::new(selection) })
        })?,
    )?;

    Ok(t)
}

// A live selection: its pins sit in the buffer, and what Lua reads is spans as they are now.
pub(crate) struct LuaSelection {
    buf: Rc<RefCell<Buffer>>,
    pub(crate) selection: RefCell<Selection>,
}

impl LuaSelection {
    fn spans(&self) -> (Vec<Span>, usize) {
        let buf = self.buf.borrow();

        self.selection.borrow().spans(&buf)
    }
}

impl LuaUserData for LuaSelection {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("buf", |_, this| Ok(LuaBuffer(this.buf.clone())));
        fields.add_field_method_get("ranges", |lua, this| {
            this.spans().0.iter().map(|s| range_table(lua, s.anchor, s.head)).collect::<LuaResult<Vec<_>>>()
        });
        fields.add_field_method_get("primary", |_, this| Ok(this.spans().1 + 1));
    }

    // Setting takes the old ranges out of the buffer.
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("set", |_, this, (ranges, primary): (Vec<LuaTable>, Option<usize>)| {
            if ranges.is_empty() {
                return Err(LuaError::runtime("sel:set: at least one range required"));
            }

            let mut spans = Vec::with_capacity(ranges.len());

            for r in &ranges {
                spans.push(Span { anchor: r.get("anchor")?, head: r.get("head")? });
            }

            let mut buf = this.buf.borrow_mut();

            for span in &spans {
                boundary(&buf, span.anchor)?;
                boundary(&buf, span.head)?;
            }

            this.selection.borrow_mut().set(&mut buf, &spans, primary.unwrap_or(1).saturating_sub(1));

            Ok(())
        });
    }
}

fn range_table(lua: &Lua, anchor: usize, head: usize) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set("anchor", anchor)?;
    t.set("head", head)?;

    Ok(t)
}
