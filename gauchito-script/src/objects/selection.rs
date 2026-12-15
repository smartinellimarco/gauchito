use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::{Gravity, Selection, Span};

use super::buffer::Marked;
use super::{LuaBuffer, known};

pub(crate) struct LuaSelection {
    pub(crate) buf: Rc<RefCell<Marked>>,
    pub(crate) selection: RefCell<Selection>,
}

impl LuaSelection {
    fn spans(&self) -> (Vec<Span>, usize) {
        let buf = self.buf.borrow();

        self.selection.borrow().spans(&buf)
    }

    fn range_table(lua: &Lua, span: &Span) -> LuaResult<LuaTable> {
        let t = lua.create_table()?;

        t.set("anchor", span.anchor)?;
        t.set("head", span.head)?;
        t.set("gravity", [LuaSelection::side(span.gravity.0), LuaSelection::side(span.gravity.1)])?;

        Ok(t)
    }

    fn side(gravity: Gravity) -> &'static str {
        match gravity {
            Gravity::Left => "left",
            Gravity::Right => "right",
        }
    }

    fn read_gravity(ends: Option<Vec<String>>) -> LuaResult<(Gravity, Gravity)> {
        let Some(ends) = ends else {
            return Ok((Gravity::Left, Gravity::Left));
        };
        let [anchor, head] = ends.as_slice() else {
            return Err(LuaError::runtime("sel:set: gravity is the anchor's and the head's"));
        };

        Ok((LuaBuffer::gravity(anchor, "sel:set")?, LuaBuffer::gravity(head, "sel:set")?))
    }
}

impl LuaUserData for LuaSelection {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("buf", |_, this| Ok(LuaBuffer(this.buf.clone())));

        fields.add_field_method_get("ranges", |lua, this| {
            let (spans, _) = this.spans();
            let mut ranges = Vec::new();

            for span in &spans {
                ranges.push(LuaSelection::range_table(lua, span)?);
            }

            Ok(ranges)
        });

        fields.add_field_method_get("primary", |_, this| {
            let (_, primary) = this.spans();

            Ok(primary + 1)
        });
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("set", |_, this, (ranges, primary): (Vec<LuaTable>, Option<usize>)| {
            if ranges.is_empty() {
                return Err(LuaError::runtime("sel:set: at least one range required"));
            }

            let mut spans = Vec::new();

            for range in &ranges {
                known(range, "sel:set", &["anchor", "head", "gravity"])?;

                let anchor: usize = range.get("anchor")?;
                let head: usize = range.get("head")?;
                let gravity = LuaSelection::read_gravity(range.get("gravity")?)?;

                spans.push(Span { anchor, head, gravity });
            }

            let buf = this.buf.borrow();

            for span in &spans {
                LuaBuffer::boundary(&buf, span.anchor)?;
                LuaBuffer::boundary(&buf, span.head)?;
            }

            let primary = primary.unwrap_or(1);

            if primary == 0 || primary > spans.len() {
                return Err(LuaError::runtime(format!(
                    "sel:set: primary {primary} is not one of {} ranges",
                    spans.len()
                )));
            }

            let primary = primary - 1;

            this.selection.borrow_mut().set(&buf, &spans, primary);

            Ok(())
        });

        methods.add_method("dump", |lua, this, ()| {
            let buf = this.buf.borrow();
            let mut ranges = Vec::new();

            for (anchor, head) in this.selection.borrow().pins(&buf) {
                let t = lua.create_table()?;

                t.set("anchor", anchor)?;
                t.set("head", head)?;
                ranges.push(t);
            }

            Ok(ranges)
        });
    }
}
