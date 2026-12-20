use std::cell::RefCell;
use std::ffi::c_void;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use mlua::BString;
use mlua::prelude::*;

use gauchito_core::grapheme::{next_grapheme_boundary, prev_grapheme_boundary};
use gauchito_core::lines::{
    CharClass, char_class, first_non_whitespace, last_line, left_inline, line_end, line_of, line_start, right_inline,
};
use gauchito_core::marks::{MarkId, Marks, Read, Spec};
use gauchito_core::{Buffer, Edit, Gravity, Indent, Refused, is_batch, style};
use gauchito_ui::{Line, layout};

use super::{LuaNamespace, LuaSplice, LuaVersion, Text, known};
use crate::api::Clusters;

struct Laid {
    key: (u64, u64, usize, usize, bool),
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
        if n > last_line(&buf.text().slice(..)) {
            return Err(LuaError::runtime(format!("line {n} is past the last line")));
        }

        Ok(n)
    }

    pub(crate) fn laid(lua: &Lua, buf: &Buffer, line: usize, tab_width: usize) -> Rc<Line> {
        let clusters = Clusters::of(lua);
        let key = (buf.replica(), buf.version(), line, tab_width, clusters);

        if let Some(kept) = lua.app_data_ref::<Laid>().filter(|kept| kept.key == key) {
            return kept.line.clone();
        }

        let line = Rc::new(layout(&buf.text().slice(..), line, tab_width, clusters));

        lua.set_app_data(Laid { key, line: line.clone() });

        line
    }

    fn class_name(class: CharClass) -> &'static str {
        match class {
            CharClass::Eol => "eol",
            CharClass::Whitespace => "whitespace",
            CharClass::Word => "word",
            CharClass::Punct => "punct",
        }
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

        let from = LuaBuffer::gravity(&from, "buf:mark")?;
        let to = LuaBuffer::gravity(&to, "buf:mark")?;

        Ok((from, to))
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
        fields.add_field_method_get("version", |_, this| {
            let buf = this.0.borrow();

            Ok(LuaVersion { buf: buf.replica(), n: buf.version() })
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

            Ok(last_line(&buf.text().slice(..)) + 1)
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
            let text = buf.text().slice(..);

            Ok(text.slice(line_start(&text, n)..line_end(&text, n)).to_string())
        });

        methods.add_method("bol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let n = LuaBuffer::line(&buf, n)?;

            Ok(line_start(&buf.text().slice(..), n))
        });

        methods.add_method("eol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let n = LuaBuffer::line(&buf, n)?;

            Ok(line_end(&buf.text().slice(..), n))
        });

        methods.add_method("line_at", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(line_of(&buf.text().slice(..), pos))
        });

        methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            if pos == buf.text().len() {
                return Ok("eol");
            }

            let word = word.unwrap_or_default();

            Ok(LuaBuffer::class_name(char_class(buf.text().char(pos), &word)))
        });

        methods.add_method("left", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(prev_grapheme_boundary(&buf.text().slice(..), pos))
        });

        methods.add_method("right", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(next_grapheme_boundary(&buf.text().slice(..), pos))
        });

        methods.add_method("left_inline", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(left_inline(&buf.text().slice(..), pos))
        });

        methods.add_method("right_inline", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(right_inline(&buf.text().slice(..), pos))
        });

        methods.add_method("first_non_ws", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(first_non_whitespace(&buf.text().slice(..), pos))
        });

        methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let pos = LuaBuffer::boundary(&buf, pos)?;

            let line = line_of(&buf.text().slice(..), pos);

            Ok(LuaBuffer::laid(lua, &buf, line, tw).column_of(pos))
        });

        methods.add_method("cells", |lua, this, (n, tw, word): (usize, usize, Option<String>)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let n = LuaBuffer::line(&buf, n)?;
            let line = LuaBuffer::laid(lua, &buf, n, tw);
            let word = word.unwrap_or_default();

            let mut bytes = Vec::new();
            let mut columns = Vec::new();
            let mut classes = Vec::new();

            for glyph in &line.glyphs {
                bytes.push(glyph.byte);
                columns.push(glyph.column);
                classes.push(LuaBuffer::class_name(char_class(buf.text().char(glyph.byte), &word)));
            }

            bytes.push(line.end_byte);
            columns.push(line.end_column);
            classes.push("eol");

            Ok((bytes, columns, classes))
        });

        methods.add_method("byte_of", |lua, this, (line, col, tw): (usize, usize, usize)| {
            let tw = LuaBuffer::tab_width(tw)?;
            let buf = this.0.borrow();
            let line = LuaBuffer::line(&buf, line)?;

            Ok(LuaBuffer::laid(lua, &buf, line, tw).byte_at(col))
        });

        methods.add_method("apply", |_, this, splices: Vec<LuaUserDataRef<LuaSplice>>| {
            let mut batch = Vec::new();

            for splice in &splices {
                batch.push(splice.0.clone());
            }

            let mut buf = this.0.borrow_mut();

            for splice in &batch {
                LuaBuffer::boundary(&buf, splice.from())?;
                LuaBuffer::boundary(&buf, splice.to())?;
            }

            if !is_batch(&batch) {
                return Err(LuaError::runtime("buf:apply: the splices of a batch overlap"));
            }

            Ok(changed(buf.replica(), buf.apply(&batch)))
        });

        methods.add_method("undo", |_, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let mut buf = this.0.borrow_mut();
            let mut numbers = Vec::new();

            for version in &versions {
                numbers.push(LuaVersion::number(&buf, version, "buf:undo")?);
            }

            Ok(changed(buf.replica(), buf.undo(&numbers)))
        });

        methods.add_method("map", |_, this, (pos, version, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
            let buf = this.0.borrow();
            let since = LuaVersion::number(&buf, &version, "buf:map")?;
            let gravity = LuaBuffer::gravity(&gravity, "buf:map")?;

            if !buf.had(pos, since) {
                return Err(LuaError::runtime(format!("position {pos} is not a char boundary")));
            }

            Ok(buf.map(pos, since, gravity))
        });

        methods.add_method("ops", |_, this, vector: Option<LuaString>| {
            let vector = vector.map_or(String::new(), |vector| vector.to_string_lossy());
            let ops = this.0.borrow().ops(&vector);

            Ok(ops.map(BString::from).map_err(|e| why(e, "not a vector")))
        });

        methods.add_method("vector", |_, this, ()| Ok(this.0.borrow().vector()));

        methods.add_method("merge", |_, this, ops: LuaString| {
            let mut buf = this.0.borrow_mut();

            match buf.merge(&ops.as_bytes()) {
                Ok((versions, edits)) => {
                    let mut merged = Vec::new();

                    for n in versions {
                        merged.push(LuaVersion { buf: buf.replica(), n });
                    }

                    Ok((Some(merged), Some(tables(edits)), None))
                }
                Err(e) => Ok((None, None, Some(why(e, "not ops")))),
            }
        });

        methods.add_method("name_of", |_, this, version: LuaUserDataRef<LuaVersion>| {
            let buf = this.0.borrow();
            let version = LuaVersion::number(&buf, &version, "buf:name_of")?;

            Ok(buf.name_of(version))
        });

        methods.add_method("version_of", |_, this, name: LuaString| {
            let buf = this.0.borrow();
            let version = buf.version_of(&name.to_string_lossy());

            Ok(version.map(|n| LuaVersion { buf: buf.replica(), n }).map_err(|e| why(e, "not a name")))
        });

        methods.add_method("pin", |_, this, (pos, gravity): (usize, String)| {
            let buf = this.0.borrow();
            let gravity = LuaBuffer::gravity(&gravity, "buf:pin")?;
            let pos = LuaBuffer::boundary(&buf, pos)?;

            Ok(buf.pin(pos, gravity))
        });

        methods.add_method("place", |_, this, pin: LuaString| {
            let place = this.0.borrow().place(&pin.to_string_lossy());

            Ok(place.map_err(|e| why(e, "not a pin")))
        });

        methods.add_method("replace", |_, this, source: LuaValue| {
            let bytes = Text::read(source, "buf:replace")?.bytes();
            let mut buf = this.0.borrow_mut();

            match buf.replace(&bytes) {
                Ok(done) => {
                    let (version, edits) = changed(buf.replica(), done);

                    Ok((version, Some(edits), None))
                }
                Err(e) => Ok((None, None, Some(e.to_string()))),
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

fn changed(buf: u64, done: Option<(u64, Vec<Edit>)>) -> (Option<LuaVersion>, Vec<LuaEdit>) {
    match done {
        Some((n, edits)) => (Some(LuaVersion { buf, n }), tables(edits)),
        None => (None, Vec::new()),
    }
}

fn tables(edits: Vec<Edit>) -> Vec<LuaEdit> {
    edits.into_iter().map(LuaEdit).collect()
}

fn why(refused: Refused, malformed: &'static str) -> &'static str {
    match refused {
        Refused::Malformed => malformed,
        Refused::OutOfOrder => "out of order",
    }
}

struct LuaEdit(Edit);

impl IntoLua for LuaEdit {
    fn into_lua(self, lua: &Lua) -> LuaResult<LuaValue> {
        let t = lua.create_table()?;

        t.set("from", self.0.from)?;
        t.set("removed", self.0.removed)?;
        t.set("new_to", self.0.new_to)?;

        Ok(LuaValue::Table(t))
    }
}
