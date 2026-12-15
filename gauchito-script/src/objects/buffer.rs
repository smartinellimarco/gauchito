use std::cell::RefCell;
use std::ffi::c_void;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::marks::{MarkId, Marks, Read, Spec};
use gauchito_core::movement::{
    CharClass, LINES, char_class, last_navigable_line, line_of, move_first_non_whitespace, move_left, move_left_inline,
    move_line_end, move_right, move_right_inline, move_to_line,
};
use gauchito_core::{Buffer, BufferId, Edit, Gravity, Indent, Refused, is_batch, style};
use gauchito_ui::{Line, layout};

use super::{LuaNamespace, LuaSplice, LuaVersion, Text, known};
use crate::api::Clusters;

struct Laid {
    key: (BufferId, u64, usize, usize, bool),
    line: Rc<Line>,
}

// What a mark carries: the plain values of Lua, copied in when the mark is made and out when it is
// read, so nothing a config holds can change under the buffer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Data {
    Boolean(bool),
    Integer(i64),
    Number(f64),
    String(Vec<u8>),
    Table(Vec<(Data, Data)>),
}

// A `gauchito.Buffer`: the text and, beside it, the marks that live on it.
pub(crate) struct Marked {
    pub(crate) buf: Buffer,
    pub(crate) marks: Marks<Data>,
}

impl Deref for Marked {
    type Target = Buffer;

    fn deref(&self) -> &Buffer {
        &self.buf
    }
}

impl DerefMut for Marked {
    fn deref_mut(&mut self) -> &mut Buffer {
        &mut self.buf
    }
}

#[derive(Clone)]
pub(crate) struct LuaBuffer(pub(crate) Rc<RefCell<Marked>>);

impl LuaBuffer {
    pub(crate) fn new(buf: Buffer) -> LuaBuffer {
        LuaBuffer(Rc::new(RefCell::new(Marked { buf, marks: Marks::default() })))
    }

    pub(crate) fn boundary(buf: &Buffer, pos: usize) -> LuaResult<usize> {
        if pos > buf.text().len() || !buf.text().is_char_boundary(pos) {
            return Err(LuaError::runtime(format!("position {pos} is not a char boundary")));
        }

        Ok(pos)
    }

    pub(crate) fn range(buf: &Buffer, from: usize, to: usize, who: &str) -> LuaResult<(usize, usize)> {
        if from > to {
            return Err(LuaError::runtime(format!("{who}: from {from} is past to {to}")));
        }

        Ok((LuaBuffer::boundary(buf, from)?, LuaBuffer::boundary(buf, to)?))
    }

    fn line(buf: &Buffer, n: usize) -> LuaResult<usize> {
        if n > last_navigable_line(&buf.text().slice(..)) {
            return Err(LuaError::runtime(format!("line {n} is past the last line")));
        }

        Ok(n)
    }

    fn laid(lua: &Lua, buf: &Buffer, line: usize, tab_width: usize) -> Rc<Line> {
        let clusters = Clusters::of(lua);
        let key = (buf.id, buf.version(), line, tab_width, clusters);

        if let Some(kept) = lua.app_data_ref::<Laid>().filter(|kept| kept.key == key) {
            return kept.line.clone();
        }

        let line = Rc::new(layout(&buf.text().slice(..), line, tab_width, clusters));

        lua.set_app_data(Laid { key, line: line.clone() });

        line
    }

    pub(crate) fn tab_width(width: usize) -> LuaResult<usize> {
        if width == 0 {
            return Err(LuaError::runtime("tab width must be at least 1"));
        }

        Ok(width)
    }

    fn mark_table(lua: &Lua, read: &Read<Data>) -> LuaResult<LuaTable> {
        let t = lua.create_table()?;

        t.set("id", read.id.0)?;
        t.set("from", read.from)?;
        t.set("to", read.to)?;

        if let Some(data) = &read.data {
            t.set("data", LuaBuffer::lua_of(lua, data)?)?;
        }

        Ok(t)
    }

    pub(crate) fn gravity(name: &str, who: &str) -> LuaResult<Gravity> {
        match name {
            "left" => Ok(Gravity::Left),
            "right" => Ok(Gravity::Right),
            _ => Err(LuaError::runtime(format!("{who}: gravity is 'left' or 'right', not '{name}'"))),
        }
    }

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
            let pos = LuaBuffer::boundary(&buf, pos)?;

            if pos == buf.text().len() {
                return Ok(String::new());
            }

            Ok(buf.text().char(pos).to_string())
        });

        methods.add_method("slice", |_, this, (from, to): (usize, usize)| {
            let buf = this.0.borrow();
            let (from, to) = LuaBuffer::range(&buf, from, to, "buf:slice")?;

            Ok(buf.text().slice(from..to).to_string())
        });

        methods.add_method("line", |_, this, n: usize| {
            let buf = this.0.borrow();
            let n = LuaBuffer::line(&buf, n)?;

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
            let n = LuaBuffer::line(&buf, n)?;

            Ok(move_to_line(&buf.text().slice(..), n))
        });

        methods.add_method("eol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let n = LuaBuffer::line(&buf, n)?;
            let text = buf.text().slice(..);
            let bol = move_to_line(&text, n);

            Ok(move_line_end(&text, bol))
        });

        methods.add_method("line_at", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;
            let len = buf.text().len();

            if len == 0 {
                return Ok(0);
            }

            if pos == len {
                let last = buf.text().byte(len - 1);

                if last == b'\n' || last == b'\r' {
                    return Ok(buf.text().len_lines(LINES) - 1);
                }

                return Ok(buf.text().byte_to_line_idx(len - 1, LINES));
            }

            Ok(buf.text().byte_to_line_idx(pos, LINES))
        });

        methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            if pos == buf.text().len() {
                return Ok("eol");
            }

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

        methods.add_method("first_non_ws", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(move_first_non_whitespace(&buf.text().slice(..), pos))
        });

        methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            let line = line_of(&buf.text().slice(..), pos);

            Ok(LuaBuffer::laid(lua, &buf, line, tw).column_of(pos))
        });

        methods.add_method("byte_of", |lua, this, (line, col, tw): (usize, usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let line = LuaBuffer::line(&buf, line)?;

            Ok(LuaBuffer::laid(lua, &buf, line, tw).byte_at(col))
        });

        methods.add_method("apply", |lua, this, splices: Vec<LuaUserDataRef<LuaSplice>>| {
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

            let done = buf.apply(&batch);

            changed(lua, buf.id, done)
        });

        methods.add_method("undo", |lua, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let mut buf = this.0.borrow_mut();
            let mut numbers = Vec::new();

            for version in &versions {
                numbers.push(LuaVersion::number(&buf, version, "buf:undo")?);
            }

            let undone = buf.undo(&numbers);

            changed(lua, buf.id, undone)
        });

        methods.add_method("map", |_, this, (pos, version, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
            let buf = this.0.borrow();
            let since = LuaVersion::number(&buf, &version, "buf:map")?;
            let gravity = LuaBuffer::gravity(&gravity, "buf:map")?;

            LuaBuffer::boundary(&buf, buf.map(pos, since, gravity))
        });

        methods.add_method("ops", |lua, this, since: LuaValue| {
            let buf = this.0.borrow();

            if let LuaValue::String(vector) = &since {
                let ops = match vector.to_str() {
                    Ok(vector) => buf.ops_past(&vector),
                    Err(_) => Err(Refused::Malformed),
                };

                return match ops {
                    Ok(ops) => lua.create_string(ops)?.into_lua_multi(lua),
                    Err(_) => (LuaNil, "not a vector").into_lua_multi(lua),
                };
            }

            let since: Option<LuaUserDataRef<LuaVersion>> = lua.unpack(since)?;
            let since = match &since {
                Some(version) => Some(LuaVersion::number(&buf, version, "buf:ops")?),
                None => None,
            };

            lua.create_string(buf.ops(since))?.into_lua_multi(lua)
        });

        methods.add_method("vector", |_, this, ()| Ok(this.0.borrow().vector()));

        methods.add_method("merge", |lua, this, ops: LuaString| {
            let mut buf = this.0.borrow_mut();

            match buf.merge(&ops.as_bytes()) {
                Ok((versions, edits)) => {
                    let list = lua.create_table()?;

                    for n in versions {
                        list.push(LuaVersion { buf: buf.id, n })?;
                    }

                    (list, edit_tables(lua, edits)?).into_lua_multi(lua)
                }
                Err(Refused::Malformed) => (LuaNil, LuaNil, "not ops").into_lua_multi(lua),
                Err(Refused::OutOfOrder) => (LuaNil, LuaNil, "out of order").into_lua_multi(lua),
            }
        });

        methods.add_method("op", |_, this, version: LuaUserDataRef<LuaVersion>| {
            let buf = this.0.borrow();
            let version = LuaVersion::number(&buf, &version, "buf:op")?;

            Ok(buf.op_of(version))
        });

        methods.add_method("batch", |lua, this, op: LuaString| {
            let buf = this.0.borrow();

            let batch = match op.to_str() {
                Ok(op) => buf.batch_of(&op),
                Err(_) => Err(Refused::Malformed),
            };

            match batch {
                Ok(n) => LuaVersion { buf: buf.id, n }.into_lua_multi(lua),
                Err(Refused::Malformed) => (LuaNil, "not an op").into_lua_multi(lua),
                Err(Refused::OutOfOrder) => (LuaNil, "out of order").into_lua_multi(lua),
            }
        });

        methods.add_method("dump", |lua, this, ()| {
            let buf = this.0.borrow();
            let dump = buf.dump();
            let fragments = lua.create_table()?;
            let batches = lua.create_table()?;
            let marks = lua.create_table()?;

            for piece in dump.pieces {
                let t = lua.create_table()?;

                t.set("id", piece.id)?;
                t.set("op", piece.op)?;
                t.set("part", piece.part)?;
                t.set("start", piece.start)?;
                t.set("len", piece.len)?;
                t.set("visible", piece.visible)?;
                t.set("deletes", piece.deletes)?;
                t.set("text", piece.text)?;
                fragments.push(t)?;
            }

            for batch in dump.batches {
                let t = lua.create_table()?;

                let cuts = lua.create_table()?;

                for said in batch.cuts {
                    let cut = lua.create_table()?;
                    let removed = lua.create_table()?;

                    for (from, len) in said.removed {
                        let run = lua.create_table()?;

                        run.set("from", from)?;
                        run.set("len", len)?;
                        removed.push(run)?;
                    }

                    cut.set("after", said.after)?;
                    cut.set("removed", removed)?;
                    cut.set("text", said.text)?;
                    cuts.push(cut)?;
                }

                t.set("version", LuaVersion { buf: buf.id, n: batch.version })?;
                t.set("op", batch.op)?;
                t.set("cuts", cuts)?;
                t.set("undoes", batch.undoes)?;
                t.set("out", batch.out)?;
                batches.push(t)?;
            }

            for (from, to, data) in buf.marks.pins(&buf) {
                let t = lua.create_table()?;

                t.set("from", from)?;
                t.set("to", to)?;

                if let Some(data) = &data {
                    t.set("data", LuaBuffer::lua_of(lua, data)?)?;
                }

                marks.push(t)?;
            }

            let nodes = lua.create_table()?;
            let index = lua.create_table()?;

            for (id, node) in dump.nodes.into_iter().enumerate() {
                let t = lua.create_table()?;

                t.set("id", id)?;
                t.set("parent", node.parent)?;
                t.set("visible", node.width[0])?;
                t.set("hidden", node.width[1])?;
                t.set("count", node.width[2])?;
                t.set("leaf", node.leaf)?;
                t.set("holds", node.holds)?;
                nodes.push(t)?;
            }

            for entry in dump.index {
                let t = lua.create_table()?;

                t.set("op", entry.op)?;
                t.set("part", entry.part)?;
                t.set("start", entry.start)?;
                t.set("id", entry.id)?;
                index.push(t)?;
            }

            let all = lua.create_table()?;

            all.set("root", dump.root)?;
            all.set("nodes", nodes)?;
            all.set("index", index)?;
            all.set("hidden", dump.hidden)?;
            all.set("fragments", fragments)?;
            all.set("batches", batches)?;
            all.set("marks", marks)?;

            Ok(all)
        });

        methods.add_method("pin", |_, this, (pos, gravity): (usize, String)| {
            let buf = this.0.borrow();
            let gravity = LuaBuffer::gravity(&gravity, "buf:pin")?;
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(buf.pin(pos, gravity))
        });

        methods.add_method("place", |lua, this, pin: LuaString| {
            let buf = this.0.borrow();

            let place = match pin.to_str() {
                Ok(pin) => buf.place(&pin),
                Err(_) => Err(Refused::Malformed),
            };

            match place {
                Ok(pos) => pos.into_lua_multi(lua),
                Err(Refused::Malformed) => (LuaNil, "not a pin").into_lua_multi(lua),
                Err(Refused::OutOfOrder) => (LuaNil, "out of order").into_lua_multi(lua),
            }
        });

        methods.add_method("replace", |lua, this, source: LuaValue| {
            let bytes = Text::read(source, "buf:replace")?.bytes();
            let mut buf = this.0.borrow_mut();

            match buf.replace(&bytes) {
                Ok(done) => changed(lua, buf.id, done),
                Err(e) => (LuaNil, LuaNil, e.to_string()).into_lua_multi(lua),
            }
        });

        methods.add_method("mark", |_, this, (ns, marks): (LuaUserDataRef<LuaNamespace>, Vec<LuaTable>)| {
            let mut specs = Vec::new();

            for mark in &marks {
                known(mark, "buf:mark", &["from", "to", "gravity", "data"])?;

                let from: usize = mark.get("from")?;
                let to: usize = mark.get("to")?;
                let gravity = LuaBuffer::read_gravity(mark.get("gravity")?)?;
                let data = LuaBuffer::read_data(mark.get("data")?)?;

                specs.push(Spec { from, to, gravity, data });
            }

            let held = &mut *this.0.borrow_mut();

            for spec in &specs {
                LuaBuffer::range(&held.buf, spec.from, spec.to, "buf:mark")?;
            }

            let mut ids = Vec::new();

            for id in held.marks.mark(&held.buf, &ns.0, specs) {
                ids.push(id.0);
            }

            Ok(ids)
        });

        methods.add_method("unmark", |_, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
            let mut marks = Vec::new();

            for id in ids {
                marks.push(MarkId(id));
            }

            let mut held = this.0.borrow_mut();

            match held.marks.unmark(&ns.0, &marks) {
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
                let held = this.0.borrow();

                held.marks.marks(&held.buf, &ns.0, &marks)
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
            this.0.borrow_mut().marks.clear(&ns.0);

            Ok(())
        });

        methods.add_method("marks_in", |lua, this, (ns, from, to): (LuaUserDataRef<LuaNamespace>, usize, usize)| {
            let reads = {
                let held = &mut *this.0.borrow_mut();
                let (from, to) = LuaBuffer::range(&held.buf, from, to, "buf:marks_in")?;

                held.marks.marks_in(&held.buf, &ns.0, from, to)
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

    (LuaVersion { buf, n }, edit_tables(lua, edits)?).into_lua_multi(lua)
}

fn edit_tables(lua: &Lua, edits: Vec<Edit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for edit in edits {
        let t = lua.create_table()?;

        t.set("from", edit.from)?;
        t.set("removed", edit.removed)?;
        t.set("new_to", edit.new_to)?;
        list.push(t)?;
    }

    Ok(list)
}
