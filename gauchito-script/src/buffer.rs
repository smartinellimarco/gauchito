use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use mlua::prelude::*;
use ropey::RopeSlice;

use gauchito_core::marks::{Data, MarkId, Namespace, Read, Spec};
use gauchito_core::movement::{
    CharClass, LINES, char_class, last_navigable_line, move_doc_end, move_first_non_whitespace, move_left,
    move_left_inline, move_line_end, move_line_start, move_right, move_right_inline, move_to_line,
};
use gauchito_core::style;
use gauchito_core::{Buffer, BufferId, Gravity, Indent, Missing, Splice, is_batch};
use gauchito_ui::{byte_at, column_of};

use crate::env::{clusters, tab_width};
use crate::selection::LuaSelection;

pub(crate) fn buf_table(lua: &Lua) -> LuaResult<LuaTable> {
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

pub(crate) fn splice_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;

    t.set(
        "new",
        lua.create_function(|_, (p, q, text): (usize, usize, String)| {
            if p > q {
                return Err(LuaError::runtime(format!("splice.new: p ({p}) must be <= q ({q})")));
            }

            Ok(LuaSplice(Splice::new(p, q, text)))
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
        add_marks(methods);

        methods.add_method(
            "apply",
            |_, this, (splices, by): (Vec<LuaUserDataRef<LuaSplice>>, Option<LuaUserDataRef<LuaSelection>>)| {
                let mut buf = this.0.borrow_mut();
                let batch: Vec<Splice> = splices.iter().map(|s| s.0.clone()).collect();
                for s in &batch {
                    boundary(&buf, s.p())?;
                    boundary(&buf, s.q())?;
                }
                if !is_batch(&batch) {
                    return Err(LuaError::runtime("buf:apply: the splices of a batch overlap"));
                }
                let version = buf.apply(&batch, by.map(|sel| sel.selection.borrow().author()));
                Ok(version.map(|n| LuaVersion { buf: buf.id, n }))
            },
        );

        methods.add_method("undo", |_, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let mut buf = this.0.borrow_mut();
            let versions = versions_of(&buf, &versions, "buf:undo")?;
            let version = buf.undo(&versions).map_err(|e| missing(e, "buf:undo"))?;

            Ok(version.map(|n| LuaVersion { buf: buf.id, n }))
        });

        methods.add_method("map", |_, this, (pos, v, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
            let buf = this.0.borrow();
            let v = versions_of(&buf, &[v], "buf:map")?[0];
            let gravity = match gravity.as_str() {
                "left" => Gravity::Left,
                "right" => Gravity::Right,
                other => {
                    return Err(LuaError::runtime(format!("buf:map: gravity is 'left' or 'right', not '{other}'")));
                }
            };

            buf.map(pos, v, gravity).map_err(|e| missing(e, "buf:map"))
        });

        methods.add_method("forget", |_, this, v: LuaUserDataRef<LuaVersion>| {
            let mut buf = this.0.borrow_mut();
            let v = versions_of(&buf, &[v], "buf:forget")?[0];

            buf.forget(v);

            Ok(())
        });

        methods.add_method("replace", |_, this, source: LuaValue| {
            let bytes = text_of(source, "buf:replace")?.chunks().concat();

            Ok(match this.0.borrow_mut().replace(&bytes) {
                Ok(()) => (Some(true), None),
                Err(e) => (None, Some(e.to_string())),
            })
        });

        methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
            let buf = this.0.borrow();
            let pos = boundary(&buf, pos)?;

            Ok(column_of(&buf.text().slice(..), pos, tab_width(tw)?, clusters(lua)))
        });

        methods.add_method("byte_of", |lua, this, (line, col, tw): (usize, usize, usize)| {
            let buf = this.0.borrow();

            Ok(byte_at(&buf.text().slice(..), line, col, tab_width(tw)?, clusters(lua)))
        });

        methods.add_method("len", |_, this, ()| Ok(this.0.borrow().text().len()));

        methods.add_method("line_ending", |_, this, ()| Ok(style::line_ending(&this.0.borrow().text().slice(..))));

        methods.add_method("indent", |lua, this, ()| {
            let Some(indent) = style::indent(&this.0.borrow().text().slice(..)) else {
                return Ok(None);
            };
            let t = lua.create_table()?;

            match indent {
                Indent::Tabs => t.set("style", "tabs")?,
                Indent::Spaces(size) => {
                    t.set("style", "spaces")?;
                    t.set("size", size)?;
                }
            }

            Ok(Some(t))
        });

        methods.add_method("ends_with_newline", |_, this, ()| {
            Ok(style::ends_with_newline(&this.0.borrow().text().slice(..)))
        });

        methods.add_method("line_count", |_, this, ()| Ok(last_navigable_line(&this.0.borrow().text().slice(..)) + 1));

        methods.add_method("char", |_, this, pos: usize| {
            let buf = this.0.borrow();

            if pos >= buf.text().len() {
                return Ok(String::new());
            }

            Ok(buf.text().char(boundary(&buf, pos)?).to_string())
        });

        methods.add_method("slice", |_, this, (from, to): (usize, usize)| {
            let buf = this.0.borrow();
            let to = boundary(&buf, to.min(buf.text().len()))?;
            let from = boundary(&buf, from.min(to))?;

            Ok(buf.text().slice(from..to).to_string())
        });

        methods.add_method("line", |_, this, n: usize| {
            let buf = this.0.borrow();

            if n >= buf.text().len_lines(LINES) {
                return Ok(String::new());
            }

            let line: String = buf.text().line(n, LINES).chars().take_while(|&c| c != '\n').collect();

            Ok(line.trim_end_matches('\r').to_string())
        });

        methods.add_method("bol", |_, this, n: usize| Ok(move_to_line(&this.0.borrow().text().slice(..), n)));

        methods.add_method("eol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let text = buf.text().slice(..);

            Ok(move_line_end(&text, move_to_line(&text, n)))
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

            Ok(buf.text().byte_to_line_idx(boundary(&buf, pos)?, LINES))
        });

        methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
            let buf = this.0.borrow();

            if pos >= buf.text().len() {
                return Ok("eol");
            }

            Ok(match char_class(buf.text().char(boundary(&buf, pos)?), word.as_deref().unwrap_or("")) {
                CharClass::Eol => "eol",
                CharClass::Whitespace => "whitespace",
                CharClass::Word => "word",
                CharClass::Punct => "punct",
            })
        });

        add_kernel(methods, "left", move_left);
        add_kernel(methods, "right", move_right);
        add_kernel(methods, "left_inline", move_left_inline);
        add_kernel(methods, "right_inline", move_right_inline);
        add_kernel(methods, "line_start_of", move_line_start);
        add_kernel(methods, "line_end_of", move_line_end);
        add_kernel(methods, "first_non_ws", move_first_non_whitespace);

        methods.add_method("doc_end", |_, this, ()| Ok(move_doc_end(&this.0.borrow().text().slice(..), 0)));
    }
}

fn add_kernel<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M, name: &str, kernel: fn(&RopeSlice, usize) -> usize) {
    methods.add_method(name, move |_, this, pos: usize| {
        let buf = this.0.borrow();

        Ok(kernel(&buf.text().slice(..), boundary(&buf, pos)?))
    });
}

fn add_marks<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    // All or none: every mark is checked before any is made.
    methods.add_method("mark", |_, this, (ns, marks): (LuaUserDataRef<LuaNamespace>, Vec<LuaTable>)| {
        let mut specs = Vec::with_capacity(marks.len());

        for mark in &marks {
            let (from, to): (usize, usize) = (mark.get("from")?, mark.get("to")?);

            if from > to {
                return Err(LuaError::runtime(format!("buf:mark: from {from} is past to {to}")));
            }

            specs.push(Spec { from, to, gravity: gravity(mark.get("gravity")?)?, data: data(mark.get("data")?)? });
        }

        let mut buf = this.0.borrow_mut();

        for spec in &specs {
            boundary(&buf, spec.from)?;
            boundary(&buf, spec.to)?;
        }

        let ids = buf.mark(&ns.0, specs);

        Ok(ids.into_iter().map(|id| id.0).collect::<Vec<_>>())
    });

    methods.add_method("unmark", |_, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
        let ids: Vec<MarkId> = ids.into_iter().map(MarkId).collect();
        this.0
            .borrow_mut()
            .unmark(&ns.0, &ids)
            .map_err(|id| LuaError::runtime(format!("buf:unmark: {} is not a mark of this namespace", id.0)))
    });

    methods.add_method("marks", |lua, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
        let ids: Vec<MarkId> = ids.into_iter().map(MarkId).collect();
        let reads = this
            .0
            .borrow_mut()
            .marks(&ns.0, &ids)
            .map_err(|id| LuaError::runtime(format!("buf:marks: {} is not a mark of this namespace", id.0)))?;

        reads.iter().map(|read| mark_table(lua, read)).collect::<LuaResult<Vec<_>>>()
    });

    methods.add_method("clear", |_, this, ns: LuaUserDataRef<LuaNamespace>| {
        this.0.borrow_mut().clear(&ns.0);
        Ok(())
    });

    methods.add_method("marks_in", |lua, this, (ns, from, to): (LuaUserDataRef<LuaNamespace>, usize, usize)| {
        let reads = this.0.borrow_mut().marks_in(&ns.0, from, to);

        reads.iter().map(|read| mark_table(lua, read)).collect::<LuaResult<Vec<_>>>()
    });
}

// Ropey 2 panics on offsets inside a char; a script gets a Lua error instead.
pub(crate) fn boundary(buf: &Buffer, pos: usize) -> LuaResult<usize> {
    if pos <= buf.text().len() && buf.text().is_char_boundary(pos) {
        Ok(pos)
    } else {
        Err(LuaError::runtime(format!("position {pos} is not a char boundary")))
    }
}

// Text a request consumes: a string as given, or a buffer's text, whole or `{ buf, from, to }`,
// taken as a clone of its rope, which costs a pointer, so it never has to cross into Lua.
pub(crate) enum Text {
    Bytes(Vec<u8>),
    Rope(ropey::Rope, usize, usize),
}

impl Text {
    pub(crate) fn chunks(&self) -> Vec<&[u8]> {
        match self {
            Text::Bytes(bytes) => vec![bytes],
            Text::Rope(rope, from, to) => rope.slice(*from..*to).chunks().map(str::as_bytes).collect(),
        }
    }
}

pub(crate) fn text_of(value: LuaValue, what: &str) -> LuaResult<Text> {
    let (buf, from, to) = match value {
        LuaValue::String(s) => return Ok(Text::Bytes(s.as_bytes().to_vec())),
        LuaValue::UserData(u) => (u.borrow::<LuaBuffer>()?, None, None),
        LuaValue::Table(t) => (t.get::<LuaUserDataRef<LuaBuffer>>(1)?, t.get(2)?, t.get(3)?),
        _ => {
            return Err(LuaError::runtime(format!("{what}: a string, a buffer or {{ buf, from, to }}")));
        }
    };
    let buf = buf.0.borrow();
    let len = buf.text().len();
    let to = boundary(&buf, to.unwrap_or(len).min(len))?;
    let from = boundary(&buf, from.unwrap_or(0).min(to))?;

    Ok(Text::Rope(buf.text().clone(), from, to))
}

// Opaque on purpose: Lua compares it and nothing else, so it can become a CRDT frontier. It names
// its buffer, so a version of one is never taken for a version of another.
struct LuaVersion {
    buf: BufferId,
    n: u64,
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaVersion>| {
            Ok(this.buf == other.buf && this.n == other.n)
        });
    }
}

fn versions_of(buf: &Buffer, versions: &[LuaUserDataRef<LuaVersion>], name: &str) -> LuaResult<Vec<u64>> {
    versions
        .iter()
        .map(|v| {
            if v.buf == buf.id {
                Ok(v.n)
            } else {
                Err(LuaError::runtime(format!("{name}: a version of another buffer")))
            }
        })
        .collect()
}

fn missing(e: Missing, name: &str) -> LuaError {
    LuaError::runtime(match e {
        Missing::Start => format!("{name}: the version a buffer starts at has no batch"),
        Missing::Forgotten => format!("{name}: that version was forgotten"),
    })
}

pub(crate) struct LuaSplice(Splice);

impl LuaUserData for LuaSplice {}

// A namespace for Lua: when the collector takes it, its marks go from every buffer.
pub(crate) struct LuaNamespace(Namespace);

impl LuaUserData for LuaNamespace {}

pub(crate) fn ns(_: &Lua, (): ()) -> LuaResult<LuaNamespace> {
    Ok(LuaNamespace(Namespace::new()))
}

fn mark_table(lua: &Lua, read: &Read) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set("id", read.id.0)?;
    t.set("from", read.from)?;
    t.set("to", read.to)?;
    t.set("data", read.data.as_deref().map(|data| lua_of(lua, data)).transpose()?)?;
    Ok(t)
}

// Without one a mark doesn't grow: text typed at either edge stays out.
fn gravity(ends: Option<LuaTable>) -> LuaResult<(Gravity, Gravity)> {
    let Some(ends) = ends else { return Ok((Gravity::Right, Gravity::Left)) };
    let (from, to): (String, String) = (ends.get(1)?, ends.get(2)?);
    let end = |name: &str| match name {
        "left" => Ok(Gravity::Left),
        "right" => Ok(Gravity::Right),
        other => Err(LuaError::runtime(format!("buf:mark: unknown gravity {other}, 'left' or 'right'"))),
    };
    Ok((end(&from)?, end(&to)?))
}

fn data(value: LuaValue) -> LuaResult<Option<Data>> {
    match value {
        LuaNil => Ok(None),
        value => plain(value, &mut Vec::new()).map(Some),
    }
}

// `inside` holds the tables on the way down, so a table that holds itself is caught.
fn plain(value: LuaValue, inside: &mut Vec<*const c_void>) -> LuaResult<Data> {
    match value {
        LuaValue::Boolean(b) => Ok(Data::Boolean(b)),
        LuaValue::Integer(n) => Ok(Data::Integer(n)),
        LuaValue::Number(n) => Ok(Data::Number(n)),
        LuaValue::String(s) => Ok(Data::String(s.as_bytes().to_vec())),
        LuaValue::Table(t) => {
            if inside.contains(&t.to_pointer()) {
                return Err(LuaError::runtime("buf:mark: data holds itself"));
            }
            inside.push(t.to_pointer());
            let pairs = t
                .pairs::<LuaValue, LuaValue>()
                .map(|pair| {
                    let (k, v) = pair?;
                    Ok((plain(k, inside)?, plain(v, inside)?))
                })
                .collect::<LuaResult<Vec<_>>>()?;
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
    Ok(match data {
        Data::Boolean(b) => LuaValue::Boolean(*b),
        Data::Integer(n) => LuaValue::Integer(*n),
        Data::Number(n) => LuaValue::Number(*n),
        Data::String(s) => LuaValue::String(lua.create_string(s)?),
        Data::Table(pairs) => {
            let t = lua.create_table()?;
            for (k, v) in pairs {
                t.raw_set(lua_of(lua, k)?, lua_of(lua, v)?)?;
            }
            LuaValue::Table(t)
        }
    })
}
