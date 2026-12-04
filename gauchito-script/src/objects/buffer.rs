use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::marks::{Data, MarkId, Read, Spec};
use gauchito_core::movement::{
    CharClass, LINES, char_class, last_navigable_line, move_doc_end, move_first_non_whitespace, move_left,
    move_left_inline, move_line_end, move_line_start, move_right, move_right_inline, move_to_line,
};
use gauchito_core::{Buffer, BufferId, Edit, Gravity, Indent, is_batch, style};
use gauchito_ui::{byte_at, column_of};

use super::{LuaNamespace, LuaSelection, LuaSplice, LuaVersion, Text};
use crate::api::Clusters;

#[derive(Clone)]
pub(crate) struct LuaBuffer(pub(crate) Rc<RefCell<Buffer>>);

impl LuaBuffer {
    pub(crate) fn new(buf: Buffer) -> LuaBuffer {
        LuaBuffer(Rc::new(RefCell::new(buf)))
    }

    // Ropey 2 panics on offsets inside a char; a script gets a Lua error instead.
    pub(crate) fn boundary(buf: &Buffer, pos: usize) -> LuaResult<usize> {
        if pos > buf.text().len() || !buf.text().is_char_boundary(pos) {
            return Err(LuaError::runtime(format!("position {pos} is not a char boundary")));
        }

        Ok(pos)
    }

    // A tab has to reach a stop.
    pub(crate) fn tab_width(width: usize) -> LuaResult<usize> {
        if width == 0 {
            return Err(LuaError::runtime("tab width must be at least 1"));
        }

        Ok(width)
    }

    fn mark_table(lua: &Lua, read: &Read) -> LuaResult<LuaTable> {
        let t = lua.create_table()?;

        t.set("id", read.id.0)?;
        t.set("from", read.from)?;
        t.set("to", read.to)?;

        if let Some(data) = &read.data {
            t.set("data", LuaBuffer::lua_of(lua, data)?)?;
        }

        Ok(t)
    }

    // Without one a mark doesn't grow: text typed at either edge stays out.
    fn read_gravity(ends: Option<LuaTable>) -> LuaResult<(Gravity, Gravity)> {
        let Some(ends) = ends else {
            return Ok((Gravity::Right, Gravity::Left));
        };
        let from: String = ends.get(1)?;
        let to: String = ends.get(2)?;

        let from = LuaBuffer::read_end(&from)?;
        let to = LuaBuffer::read_end(&to)?;

        Ok((from, to))
    }

    fn read_end(name: &str) -> LuaResult<Gravity> {
        match name {
            "left" => Ok(Gravity::Left),
            "right" => Ok(Gravity::Right),
            _ => Err(LuaError::runtime(format!("buf:mark: unknown gravity {name}, 'left' or 'right'"))),
        }
    }

    fn read_data(value: LuaValue) -> LuaResult<Option<Data>> {
        if value.is_nil() {
            return Ok(None);
        }

        let mut inside = Vec::new();
        let data = LuaBuffer::plain(value, &mut inside)?;

        Ok(Some(data))
    }

    // `inside` holds the tables on the way down, so a table that holds itself is caught.
    fn plain(value: LuaValue, inside: &mut Vec<*const c_void>) -> LuaResult<Data> {
        match value {
            LuaValue::Boolean(b) => Ok(Data::Boolean(b)),
            LuaValue::Integer(n) => Ok(Data::Integer(n)),
            LuaValue::Number(n) => Ok(Data::Number(n)),
            LuaValue::String(s) => Ok(Data::String(s.as_bytes().to_vec())),
            LuaValue::Table(t) => {
                let pointer = t.to_pointer();

                if inside.contains(&pointer) {
                    return Err(LuaError::runtime("buf:mark: data holds itself"));
                }

                inside.push(pointer);

                let mut pairs = Vec::new();

                for pair in t.pairs::<LuaValue, LuaValue>() {
                    let (key, value) = pair?;
                    let key = LuaBuffer::plain(key, inside)?;
                    let value = LuaBuffer::plain(value, inside)?;

                    pairs.push((key, value));
                }

                inside.pop();

                Ok(Data::Table(pairs))
            }
            other => Err(LuaError::runtime(format!(
                "buf:mark: data is booleans, numbers, strings and tables of those, not a {}",
                other.type_name()
            ))),
        }
    }

    fn lua_of(lua: &Lua, data: &Data) -> LuaResult<LuaValue> {
        match data {
            Data::Boolean(b) => Ok(LuaValue::Boolean(*b)),
            Data::Integer(n) => Ok(LuaValue::Integer(*n)),
            Data::Number(n) => Ok(LuaValue::Number(*n)),
            Data::String(s) => Ok(LuaValue::String(lua.create_string(s)?)),
            Data::Table(pairs) => {
                let t = lua.create_table()?;

                for (key, value) in pairs {
                    t.raw_set(LuaBuffer::lua_of(lua, key)?, LuaBuffer::lua_of(lua, value)?)?;
                }

                Ok(LuaValue::Table(t))
            }
        }
    }
}

impl LuaUserData for LuaBuffer {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("id", |_, this| Ok(this.0.borrow().id.0));

        fields.add_field_method_get("version", |_, this| {
            let buf = this.0.borrow();

            Ok(LuaVersion { buf: buf.id, n: buf.version() })
        });
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("len", |_, this, ()| {
            let buf = this.0.borrow();

            Ok(buf.text().len())
        });

        methods.add_method("line_ending", |_, this, ()| {
            let buf = this.0.borrow();

            Ok(style::line_ending(&buf.text().slice(..)))
        });

        methods.add_method("indent", |lua, this, ()| {
            let found = {
                let buf = this.0.borrow();
                style::indent(&buf.text().slice(..))
            };
            let Some(indent) = found else {
                return Ok(None);
            };
            let t = lua.create_table()?;

            match indent {
                Indent::Tabs => {
                    t.set("style", "tabs")?;
                }
                Indent::Spaces(size) => {
                    t.set("style", "spaces")?;
                    t.set("size", size)?;
                }
            }

            Ok(Some(t))
        });

        methods.add_method("ends_with_newline", |_, this, ()| {
            let buf = this.0.borrow();

            Ok(style::ends_with_newline(&buf.text().slice(..)))
        });

        methods.add_method("line_count", |_, this, ()| {
            let buf = this.0.borrow();

            Ok(last_navigable_line(&buf.text().slice(..)) + 1)
        });

        methods.add_method("char", |_, this, pos: usize| {
            let buf = this.0.borrow();

            if pos >= buf.text().len() {
                return Ok(String::new());
            }

            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(buf.text().char(pos).to_string())
        });

        methods.add_method("slice", |_, this, (from, to): (usize, usize)| {
            let buf = this.0.borrow();
            let to = LuaBuffer::boundary(&buf, to.min(buf.text().len()))?;
            let from = LuaBuffer::boundary(&buf, from.min(to))?;

            Ok(buf.text().slice(from..to).to_string())
        });

        methods.add_method("line", |_, this, n: usize| {
            let buf = this.0.borrow();

            if n >= buf.text().len_lines(LINES) {
                return Ok(String::new());
            }

            let mut line = String::new();

            for c in buf.text().line(n, LINES).chars() {
                if c == '\n' {
                    break;
                }
                line.push(c);
            }

            Ok(line.trim_end_matches('\r').to_string())
        });

        methods.add_method("bol", |_, this, n: usize| {
            let buf = this.0.borrow();

            Ok(move_to_line(&buf.text().slice(..), n))
        });

        methods.add_method("eol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let text = buf.text().slice(..);
            let bol = move_to_line(&text, n);

            Ok(move_line_end(&text, bol))
        });

        // At EOF after a final newline the cursor sits on the empty last line, not the one before.
        methods.add_method("line_at", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let len = buf.text().len();

            if len == 0 {
                return Ok(0);
            }

            if pos >= len {
                let last = buf.text().byte(len - 1);

                if last == b'\n' || last == b'\r' {
                    return Ok(buf.text().len_lines(LINES) - 1);
                }

                return Ok(buf.text().byte_to_line_idx(len - 1, LINES));
            }

            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(buf.text().byte_to_line_idx(pos, LINES))
        });

        methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
            let buf = this.0.borrow();

            if pos >= buf.text().len() {
                return Ok("eol");
            }

            let pos = LuaBuffer::boundary(&buf, pos)?;
            let word = word.unwrap_or_default();

            match char_class(buf.text().char(pos), &word) {
                CharClass::Eol => Ok("eol"),
                CharClass::Whitespace => Ok("whitespace"),
                CharClass::Word => Ok("word"),
                CharClass::Punct => Ok("punct"),
            }
        });

        methods.add_method("left", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_left(&buf.text().slice(..), pos))
        });

        methods.add_method("right", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_right(&buf.text().slice(..), pos))
        });

        methods.add_method("left_inline", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_left_inline(&buf.text().slice(..), pos))
        });

        methods.add_method("right_inline", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_right_inline(&buf.text().slice(..), pos))
        });

        methods.add_method("line_start_of", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_line_start(&buf.text().slice(..), pos))
        });

        methods.add_method("line_end_of", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_line_end(&buf.text().slice(..), pos))
        });

        methods.add_method("first_non_ws", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_first_non_whitespace(&buf.text().slice(..), pos))
        });

        methods.add_method("doc_end", |_, this, ()| {
            let buf = this.0.borrow();

            Ok(move_doc_end(&buf.text().slice(..), 0))
        });

        methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(column_of(&buf.text().slice(..), pos, tw, Clusters::of(lua)))
        });

        methods.add_method("byte_of", |lua, this, (line, col, tw): (usize, usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();

            Ok(byte_at(&buf.text().slice(..), line, col, tw, Clusters::of(lua)))
        });

        methods.add_method(
            "apply",
            |lua, this, (splices, by): (Vec<LuaUserDataRef<LuaSplice>>, Option<LuaUserDataRef<LuaSelection>>)| {
                let mut batch = Vec::new();

                for splice in &splices {
                    batch.push(splice.0.clone());
                }

                let mut buf = this.0.borrow_mut();

                for splice in &batch {
                    LuaBuffer::boundary(&buf, splice.p())?;
                    LuaBuffer::boundary(&buf, splice.q())?;
                }

                if !is_batch(&batch) {
                    return Err(LuaError::runtime("buf:apply: the splices of a batch overlap"));
                }

                let mut author = None;

                if let Some(sel) = by {
                    author = Some(sel.selection.borrow().author());
                }

                let done = buf.apply(&batch, author);

                changed(lua, buf.id, done)
            },
        );

        methods.add_method("undo", |lua, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let mut buf = this.0.borrow_mut();
            let mut numbers = Vec::new();

            for version in &versions {
                numbers.push(LuaVersion::number(&buf, version, "buf:undo")?);
            }

            let undone = match buf.undo(&numbers) {
                Ok(undone) => undone,
                Err(e) => return Err(LuaVersion::missing(e, "buf:undo")),
            };

            changed(lua, buf.id, undone)
        });

        methods.add_method("map", |_, this, (pos, version, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
            let buf = this.0.borrow();
            let since = LuaVersion::number(&buf, &version, "buf:map")?;
            let gravity = match gravity.as_str() {
                "left" => Gravity::Left,
                "right" => Gravity::Right,
                _ => {
                    return Err(LuaError::runtime(format!("buf:map: gravity is 'left' or 'right', not '{gravity}'")));
                }
            };

            match buf.map(pos, since, gravity) {
                Ok(now) => Ok(now),
                Err(e) => Err(LuaVersion::missing(e, "buf:map")),
            }
        });

        methods.add_method("forget", |_, this, version: LuaUserDataRef<LuaVersion>| {
            let mut buf = this.0.borrow_mut();
            let up_to = LuaVersion::number(&buf, &version, "buf:forget")?;

            buf.forget(up_to);

            Ok(())
        });

        methods.add_method("replace", |lua, this, source: LuaValue| {
            let bytes = Text::read(source, "buf:replace")?.bytes();
            let mut buf = this.0.borrow_mut();

            match buf.replace(&bytes) {
                Ok(done) => changed(lua, buf.id, done),
                Err(e) => (LuaNil, e.to_string()).into_lua_multi(lua),
            }
        });

        // All or none: every mark is checked before any is made.
        methods.add_method("mark", |_, this, (ns, marks): (LuaUserDataRef<LuaNamespace>, Vec<LuaTable>)| {
            let mut specs = Vec::new();

            for mark in &marks {
                let from: usize = mark.get("from")?;
                let to: usize = mark.get("to")?;

                if from > to {
                    return Err(LuaError::runtime(format!("buf:mark: from {from} is past to {to}")));
                }

                let gravity = LuaBuffer::read_gravity(mark.get("gravity")?)?;
                let data = LuaBuffer::read_data(mark.get("data")?)?;

                specs.push(Spec { from, to, gravity, data });
            }

            let mut buf = this.0.borrow_mut();

            for spec in &specs {
                LuaBuffer::boundary(&buf, spec.from)?;
                LuaBuffer::boundary(&buf, spec.to)?;
            }

            let mut ids = Vec::new();

            for id in buf.mark(&ns.0, specs) {
                ids.push(id.0);
            }

            Ok(ids)
        });

        methods.add_method("unmark", |_, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
            let mut marks = Vec::new();

            for id in ids {
                marks.push(MarkId(id));
            }

            let mut buf = this.0.borrow_mut();

            match buf.unmark(&ns.0, &marks) {
                Ok(()) => Ok(()),
                Err(id) => Err(LuaError::runtime(format!("buf:unmark: {} is not a mark of this namespace", id.0))),
            }
        });

        methods.add_method("marks", |lua, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
            let mut marks = Vec::new();

            for id in ids {
                marks.push(MarkId(id));
            }

            let found = {
                let mut buf = this.0.borrow_mut();
                buf.marks(&ns.0, &marks)
            };
            let reads = match found {
                Ok(reads) => reads,
                Err(id) => {
                    return Err(LuaError::runtime(format!("buf:marks: {} is not a mark of this namespace", id.0)));
                }
            };
            let mut tables = Vec::new();

            for read in &reads {
                tables.push(LuaBuffer::mark_table(lua, read)?);
            }

            Ok(tables)
        });

        methods.add_method("clear", |_, this, ns: LuaUserDataRef<LuaNamespace>| {
            let mut buf = this.0.borrow_mut();

            buf.clear(&ns.0);

            Ok(())
        });

        methods.add_method("marks_in", |lua, this, (ns, from, to): (LuaUserDataRef<LuaNamespace>, usize, usize)| {
            let reads = {
                let mut buf = this.0.borrow_mut();
                buf.marks_in(&ns.0, from, to)
            };
            let mut tables = Vec::new();

            for read in &reads {
                tables.push(LuaBuffer::mark_table(lua, read)?);
            }

            Ok(tables)
        });
    }
}

fn changed(lua: &Lua, buf: BufferId, done: Option<(u64, Vec<Edit>)>) -> LuaResult<LuaMultiValue> {
    let Some((n, edits)) = done else {
        return (LuaNil, lua.create_table()?).into_lua_multi(lua);
    };

    let list = lua.create_table()?;

    for edit in edits {
        let t = lua.create_table()?;

        t.set("from", edit.from)?;
        t.set("removed", edit.removed)?;
        t.set("new_to", edit.new_to)?;
        list.push(t)?;
    }

    (LuaVersion { buf, n }, list).into_lua_multi(lua)
}
