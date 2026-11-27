use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

use mlua::prelude::*;

use gauchito_core::marks::{Data, MarkId, Namespace, Read, Spec};
use gauchito_core::movement::{
    CharClass, LINES, char_class, last_navigable_line, move_doc_end, move_first_non_whitespace, move_left,
    move_left_inline, move_line_end, move_line_start, move_right, move_right_inline, move_to_line,
};
use gauchito_core::{Buffer, BufferId, Gravity, Indent, Missing, Selection, Span, Splice, is_batch, style};
use gauchito_ui::{Color, CursorShape, Frame, Modifier, Style, byte_at, column_of};

use crate::Host;

// The language as is; io, debug, package, load, dofile and loadfile are the host's to decide.
const ALLOWED: &[&str] = &[
    "assert",
    "error",
    "pcall",
    "xpcall",
    "type",
    "tostring",
    "tonumber",
    "select",
    "next",
    "pairs",
    "ipairs",
    "rawequal",
    "rawget",
    "rawset",
    "rawlen",
    "getmetatable",
    "setmetatable",
    "collectgarbage",
    "_VERSION",
    "string",
    "table",
    "utf8",
    "math",
    "coroutine",
];

// Everything the config can call, in the order `gauchito.lua` lists it.
pub(crate) fn env(lua: &Lua, argv: Vec<String>, host: Rc<Host>) -> LuaResult<LuaTable> {
    let gauchito = lua.create_table()?;

    gauchito.set("version", env!("CARGO_PKG_VERSION"))?;
    gauchito.set("argv", argv)?;
    let cwd = std::env::current_dir()?;
    gauchito.set("cwd", cwd.to_string_lossy().into_owned())?;

    let buf = lua.create_table()?;
    let new_buf = lua.create_function(|_, bytes: Option<LuaString>| {
        let made = match bytes {
            Some(bytes) => Buffer::from_utf8(&bytes.as_bytes()),
            None => Ok(Buffer::new()),
        };

        match made {
            Ok(made) => Ok((Some(LuaBuffer::new(made)), None)),
            Err(e) => Ok((None, Some(e.to_string()))),
        }
    })?;
    buf.set("new", new_buf)?;
    gauchito.set("buf", buf)?;

    let selection = lua.create_table()?;
    let new_selection = lua.create_function(|_, buf: LuaUserDataRef<LuaBuffer>| {
        let made = Selection::new(&mut buf.0.borrow_mut(), 0);

        Ok(LuaSelection { buf: buf.0.clone(), selection: RefCell::new(made) })
    })?;
    selection.set("new", new_selection)?;
    gauchito.set("selection", selection)?;

    let splice = lua.create_table()?;
    let new_splice = lua.create_function(|_, (p, q, text): (usize, usize, String)| {
        if p > q {
            return Err(LuaError::runtime(format!("splice.new: p ({p}) must be <= q ({q})")));
        }

        Ok(LuaSplice(Splice::new(p, q, text)))
    })?;
    splice.set("new", new_splice)?;
    gauchito.set("splice", splice)?;

    let ns = lua.create_function(|_, ()| Ok(LuaNamespace(Namespace::new())))?;
    gauchito.set("ns", ns)?;

    let clipboard = lua.create_table()?;
    let getter = host.clone();
    let get = lua.create_function(move |_, ()| {
        let mut clipboard = match getter.take_clipboard() {
            Ok(clipboard) => clipboard,
            Err(e) => return Ok((None, Some(e))),
        };
        let text = clipboard.get_text();

        getter.keep_clipboard(clipboard);

        match text {
            Ok(text) => Ok((Some(text), None)),
            Err(e) => Ok((None, Some(e.to_string()))),
        }
    })?;
    let setter = host.clone();
    let set = lua.create_function(move |_, value: LuaValue| {
        let bytes = Text::read(value, "clipboard.set")?.bytes();
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok((None, Some("not utf-8".to_string())));
        };
        let mut clipboard = match setter.take_clipboard() {
            Ok(clipboard) => clipboard,
            Err(e) => return Ok((None, Some(e))),
        };
        let done = clipboard.set_text(text);

        setter.keep_clipboard(clipboard);

        match done {
            Ok(()) => Ok((Some(true), None)),
            Err(e) => Ok((None, Some(e.to_string()))),
        }
    })?;
    clipboard.set("get", get)?;
    clipboard.set("set", set)?;
    gauchito.set("clipboard", clipboard)?;

    let matcher = lua.create_table()?;
    let new_matcher = lua.create_function(|_, (items, opts): (Vec<String>, Option<LuaTable>)| {
        let mut paths = false;

        if let Some(opts) = opts {
            let asked: Option<bool> = opts.get("paths")?;
            paths = asked == Some(true);
        }

        Ok(LuaMatcher { items: Arc::new(items), paths })
    })?;
    matcher.set("new", new_matcher)?;
    gauchito.set("matcher", matcher)?;

    let width = lua.create_function(|lua, text: LuaString| {
        let text = text.to_string_lossy();

        Ok(gauchito_ui::width(&text, Clusters::of(lua)))
    })?;
    gauchito.set("width", width)?;

    let mouse_host = host.clone();
    let mouse = lua.create_function(move |_, on: bool| {
        let mut screen = mouse_host.screen("mouse")?;

        screen.mouse(on).map_err(LuaError::external)
    })?;
    gauchito.set("mouse", mouse)?;

    let frame = lua.create_function(move |_, ()| LuaFrame::new(host.clone()))?;
    gauchito.set("frame", frame)?;

    lua.set_named_registry_value("gauchito", &gauchito)?;

    let globals = lua.globals();
    let env = lua.create_table()?;

    for name in ALLOWED {
        let value: LuaValue = globals.get(*name)?;
        env.set(*name, value)?;
    }

    // Only the clock of os: the rest of it is the host's to decide.
    let lua_os: LuaTable = globals.get("os")?;
    let os = lua.create_table()?;

    os.set("time", lua_os.get::<LuaFunction>("time")?)?;
    os.set("clock", lua_os.get::<LuaFunction>("clock")?)?;
    os.set("date", lua_os.get::<LuaFunction>("date")?)?;

    env.set("os", os)?;
    env.set("gauchito", gauchito)?;

    Ok(env)
}

// One clipboard for the whole run: on X11 and Wayland whoever copies keeps serving the text, and
// dropping it loses what was copied. It is made the first time it is asked for.
impl Host {
    fn take_clipboard(&self) -> Result<arboard::Clipboard, String> {
        let kept = self.clipboard.borrow_mut().take();

        match kept {
            Some(clipboard) => Ok(clipboard),
            None => arboard::Clipboard::new().map_err(|e| e.to_string()),
        }
    }

    fn keep_clipboard(&self, clipboard: arboard::Clipboard) {
        *self.clipboard.borrow_mut() = Some(clipboard);
    }
}

// Whether the terminal draws a grapheme in one cell group, as the screen said when the run started.
pub(crate) struct Clusters(pub(crate) bool);

impl Clusters {
    // Without a screen nothing is drawn, so columns follow Unicode.
    fn of(lua: &Lua) -> bool {
        match lua.app_data_ref::<Clusters>() {
            Some(clusters) => clusters.0,
            None => true,
        }
    }
}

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
    fn tab_width(width: usize) -> LuaResult<usize> {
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
            |_, this, (splices, by): (Vec<LuaUserDataRef<LuaSplice>>, Option<LuaUserDataRef<LuaSelection>>)| {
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

                match buf.apply(&batch, author) {
                    Some(n) => Ok(Some(LuaVersion { buf: buf.id, n })),
                    None => Ok(None),
                }
            },
        );

        methods.add_method("undo", |_, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let mut buf = this.0.borrow_mut();
            let mut numbers = Vec::new();

            for version in &versions {
                numbers.push(LuaVersion::number(&buf, version, "buf:undo")?);
            }

            let undone = match buf.undo(&numbers) {
                Ok(undone) => undone,
                Err(e) => return Err(LuaVersion::missing(e, "buf:undo")),
            };

            match undone {
                Some(n) => Ok(Some(LuaVersion { buf: buf.id, n })),
                None => Ok(None),
            }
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

        methods.add_method("replace", |_, this, source: LuaValue| {
            let bytes = Text::read(source, "buf:replace")?.bytes();
            let mut buf = this.0.borrow_mut();

            match buf.replace(&bytes) {
                Ok(()) => Ok((Some(true), None)),
                Err(e) => Ok((None, Some(e.to_string()))),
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

// Text a request consumes: a string as given, or a buffer's text, whole or `{ buf, from, to }`,
// taken as a clone of its rope, which costs a pointer, so it never has to cross into Lua.
pub(crate) enum Text {
    Bytes(Vec<u8>),
    Rope(ropey::Rope, usize, usize),
}

impl Text {
    pub(crate) fn read(value: LuaValue, what: &str) -> LuaResult<Text> {
        let (buf, from, to): (LuaUserDataRef<LuaBuffer>, Option<usize>, Option<usize>) = match value {
            LuaValue::String(s) => return Ok(Text::Bytes(s.as_bytes().to_vec())),
            LuaValue::UserData(u) => (u.borrow::<LuaBuffer>()?, None, None),
            LuaValue::Table(t) => (t.get(1)?, t.get(2)?, t.get(3)?),
            _ => return Err(LuaError::runtime(format!("{what}: a string, a buffer or {{ buf, from, to }}"))),
        };
        let buf = buf.0.borrow();
        let len = buf.text().len();
        let to = match to {
            Some(to) => to.min(len),
            None => len,
        };
        let to = LuaBuffer::boundary(&buf, to)?;
        let from = match from {
            Some(from) => from.min(to),
            None => 0,
        };
        let from = LuaBuffer::boundary(&buf, from)?;

        Ok(Text::Rope(buf.text().clone(), from, to))
    }

    pub(crate) fn chunks(&self) -> Vec<&[u8]> {
        match self {
            Text::Bytes(bytes) => vec![bytes],
            Text::Rope(rope, from, to) => {
                let mut chunks = Vec::new();

                for chunk in rope.slice(*from..*to).chunks() {
                    chunks.push(chunk.as_bytes());
                }

                chunks
            }
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.chunks().concat()
    }
}

// Opaque on purpose: Lua compares it and nothing else, so it can become a CRDT frontier. It names
// its buffer, so a version of one is never taken for a version of another.
struct LuaVersion {
    buf: BufferId,
    n: u64,
}

impl LuaVersion {
    fn number(buf: &Buffer, version: &LuaVersion, name: &str) -> LuaResult<u64> {
        if version.buf != buf.id {
            return Err(LuaError::runtime(format!("{name}: a version of another buffer")));
        }

        Ok(version.n)
    }

    fn missing(e: Missing, name: &str) -> LuaError {
        match e {
            Missing::Start => LuaError::runtime(format!("{name}: the version a buffer starts at has no batch")),
            Missing::Forgotten => LuaError::runtime(format!("{name}: that version was forgotten")),
        }
    }
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaVersion>| {
            Ok(this.buf == other.buf && this.n == other.n)
        });
    }
}

struct LuaSplice(Splice);

impl LuaUserData for LuaSplice {}

// A namespace for Lua: when the collector takes it, its marks go from every buffer.
struct LuaNamespace(Namespace);

impl LuaUserData for LuaNamespace {}

// The items live in the host, so a big list crosses into Rust once and never on each key.
pub(crate) struct LuaMatcher {
    pub(crate) items: Arc<Vec<String>>,
    pub(crate) paths: bool,
}

impl LuaUserData for LuaMatcher {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("len", |_, this| Ok(this.items.len()));
    }
}

// A live selection: its pins sit in the buffer, and what Lua reads is spans as they are now.
struct LuaSelection {
    buf: Rc<RefCell<Buffer>>,
    selection: RefCell<Selection>,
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

        Ok(t)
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

    // Setting takes the old ranges out of the buffer.
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("set", |_, this, (ranges, primary): (Vec<LuaTable>, Option<usize>)| {
            if ranges.is_empty() {
                return Err(LuaError::runtime("sel:set: at least one range required"));
            }

            let mut spans = Vec::new();

            for range in &ranges {
                let anchor: usize = range.get("anchor")?;
                let head: usize = range.get("head")?;

                spans.push(Span { anchor, head });
            }

            let mut buf = this.buf.borrow_mut();

            for span in &spans {
                LuaBuffer::boundary(&buf, span.anchor)?;
                LuaBuffer::boundary(&buf, span.head)?;
            }

            let primary = match primary {
                Some(primary) => primary.saturating_sub(1),
                None => 0,
            };

            this.selection.borrow_mut().set(&mut buf, &spans, primary);

            Ok(())
        });
    }
}

// A frame of the screen, or a region of one. Lua passes plain values, this reads them, and the
// canvas draws.
struct LuaFrame {
    host: Rc<Host>,
    frame: Frame,
}

impl LuaFrame {
    fn new(host: Rc<Host>) -> LuaResult<LuaFrame> {
        let frame = {
            let screen = host.screen("frame")?;
            let (width, height) = screen.size().map_err(LuaError::external)?;

            Frame::new(width, height, screen.clusters())
        };

        Ok(LuaFrame { host, frame })
    }

    fn read_shape(name: &str) -> LuaResult<CursorShape> {
        match name {
            "block" => Ok(CursorShape::Block),
            "bar" => Ok(CursorShape::Bar),
            "underline" => Ok(CursorShape::Underline),
            _ => Err(LuaError::runtime(format!("unknown cursor shape: {name}"))),
        }
    }

    // A color is a name, '#rrggbb' or 0 to 255, and 'reset' is the terminal's.
    fn read_color(table: &LuaTable, name: &str) -> LuaResult<Option<Color>> {
        let value: LuaValue = table.get(name)?;

        if value.is_nil() {
            return Ok(None);
        }

        if let LuaValue::Integer(n) = value {
            return match u8::try_from(n) {
                Ok(index) => Ok(Some(Color::Indexed(index))),
                Err(_) => Err(LuaError::runtime(format!("{name}: a color index is 0 to 255"))),
            };
        }

        let text = value.to_string()?;

        match text.parse() {
            Ok(color) => Ok(Some(color)),
            Err(_) => Err(LuaError::runtime(format!("{name}: unknown color {text}"))),
        }
    }

    // True adds the modifier, false takes it off, nil leaves the style as it was.
    fn read_modifier(table: &LuaTable, name: &str, modifier: Modifier, style: Style) -> LuaResult<Style> {
        let on: Option<bool> = table.get(name)?;

        match on {
            Some(true) => Ok(style.add_modifier(modifier)),
            Some(false) => Ok(style.remove_modifier(modifier)),
            None => Ok(style),
        }
    }

    fn read_style(table: &LuaTable) -> LuaResult<Style> {
        let mut style = Style::new();

        if let Some(fg) = LuaFrame::read_color(table, "fg")? {
            style = style.fg(fg);
        }

        if let Some(bg) = LuaFrame::read_color(table, "bg")? {
            style = style.bg(bg);
        }

        style = LuaFrame::read_modifier(table, "bold", Modifier::BOLD, style)?;
        style = LuaFrame::read_modifier(table, "dim", Modifier::DIM, style)?;
        style = LuaFrame::read_modifier(table, "italic", Modifier::ITALIC, style)?;
        style = LuaFrame::read_modifier(table, "underline", Modifier::UNDERLINED, style)?;
        style = LuaFrame::read_modifier(table, "reverse", Modifier::REVERSED, style)?;

        Ok(style)
    }

    fn read_spans(table: Option<LuaTable>) -> LuaResult<Vec<(usize, usize, Style)>> {
        let mut spans = Vec::new();

        let Some(table) = table else {
            return Ok(spans);
        };

        for span in table.sequence_values::<LuaTable>() {
            let span = span?;
            let from: usize = span.get("from")?;
            let to: usize = span.get("to")?;
            let style = LuaFrame::read_style(&span.get("style")?)?;

            spans.push((from, to, style));
        }

        Ok(spans)
    }
}

// What `f:line(x, y, buf, n, col, tw, spans, at)` takes, in that order.
type LineArguments = (u16, u16, LuaUserDataRef<LuaBuffer>, usize, usize, usize, Option<LuaTable>, Option<usize>);

impl LuaUserData for LuaFrame {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("w", |_, this| Ok(this.frame.width()));
        fields.add_field_method_get("h", |_, this| Ok(this.frame.height()));
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("text", |_, this, (x, y, text, style): (u16, u16, String, Option<LuaTable>)| {
            let mut drawn = Style::default();

            if let Some(style) = style {
                drawn = LuaFrame::read_style(&style)?;
            }

            this.frame.text(x, y, &text, drawn);

            Ok(())
        });

        methods.add_method_mut("line", |_, this, (x, y, buf, n, col, tw, spans, at): LineArguments| {
            let tw = LuaBuffer::tab_width(tw)?;
            let spans = LuaFrame::read_spans(spans)?;
            let buf = buf.0.borrow();
            let text = buf.text().slice(..);

            let landed = this.frame.line(x, y, &text, n, col, tw, &spans, at);

            Ok(landed)
        });

        methods.add_method("region", |_, this, (x, y, w, h): (u16, u16, u16, u16)| {
            let region = this.frame.region(x, y, w, h);

            Ok(LuaFrame { host: this.host.clone(), frame: region })
        });

        methods.add_method_mut("style", |_, this, style: LuaTable| {
            let style = LuaFrame::read_style(&style)?;

            this.frame.style(style);

            Ok(())
        });

        methods.add_method_mut("clear", |_, this, ()| {
            this.frame.clear();

            Ok(())
        });

        methods.add_method_mut("cursor", |_, this, (x, y, name): (u16, u16, String)| {
            let shape = LuaFrame::read_shape(&name)?;

            this.frame.cursor(x, y, shape);

            Ok(())
        });

        methods.add_method("draw", |_, this, ()| {
            let mut screen = this.host.screen.borrow_mut();
            let screen = screen.as_mut().expect("a frame is made only once there is a screen");

            this.frame.draw(screen.as_mut()).map_err(LuaError::external)
        });
    }
}
