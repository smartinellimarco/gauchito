use std::cell::{RefCell, RefMut};
use std::rc::Rc;

use mlua::prelude::*;
use ropey::RopeSlice;

use gauchito_core::disk::Stamp;
use gauchito_core::movement::{
    CharClass, LINES, char_class, last_navigable_line, move_doc_end, move_first_non_whitespace,
    move_left, move_left_inline, move_line_end, move_line_start, move_right, move_right_inline,
    move_to_line,
};
use gauchito_core::style;
use gauchito_core::{Back, Buffer, BufferId, Gravity, Indent, Missing, Selection, Span, Splice, is_batch};

use crate::display::{byte_at, column_of};
use crate::frame::LuaFrame;
use crate::{Event, Host, Input, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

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

pub(crate) fn env(lua: &Lua, argv: Vec<String>, host: Rc<Host>) -> LuaResult<LuaTable> {
    let gauchito = lua.create_table()?;
    gauchito.set("version", env!("CARGO_PKG_VERSION"))?;
    gauchito.set("argv", argv)?;
    gauchito.set("buf", buf_table(lua)?)?;
    gauchito.set("selection", selection_table(lua)?)?;
    gauchito.set("splice", splice_table(lua)?)?;
    gauchito.set("ns", lua.create_function(crate::marks::ns)?)?;
    gauchito.set("editorconfig", lua.create_function(editorconfig)?)?;
    gauchito.set("cwd", std::env::current_dir()?.to_string_lossy().into_owned())?;
    gauchito.set("clipboard", clipboard_table(lua, host.clone())?)?;
    gauchito.set("matcher", crate::engines::matcher_table(lua)?)?;
    gauchito.set(
        "width",
        lua.create_function(|lua, text: LuaString| Ok(crate::frame::width(&text.to_string_lossy(), clusters(lua))))?,
    )?;
    let screen = host.clone();
    gauchito.set(
        "mouse",
        lua.create_function(move |_, on: bool| {
            let mut screen = screen.screen.borrow_mut();
            let screen = screen
                .as_mut()
                .ok_or_else(|| LuaError::runtime("mouse: no terminal until the config runs"))?;
            screen.mouse(on).map_err(LuaError::external)
        })?,
    )?;
    gauchito.set(
        "frame",
        lua.create_function(move |_, ()| LuaFrame::new(host.clone()))?,
    )?;
    lua.set_named_registry_value("gauchito", &gauchito)?;

    let globals = lua.globals();
    let env = lua.create_table()?;
    for name in ALLOWED {
        env.set(*name, globals.get::<LuaValue>(*name)?)?;
    }
    env.set("os", clock_table(lua, globals.get("os")?)?)?;
    env.set("gauchito", gauchito)?;
    Ok(env)
}

// Only the clock of os: the rest of it is the host's to decide.
fn clock_table(lua: &Lua, os: LuaTable) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    for name in ["time", "clock", "date"] {
        t.set(name, os.get::<LuaFunction>(name)?)?;
    }
    Ok(t)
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
            return Err(LuaError::runtime(format!(
                "{what}: a string, a buffer or {{ buf, from, to }}"
            )));
        }
    };
    let buf = buf.0.borrow();
    let len = buf.text.len();
    let to = boundary(&buf, to.unwrap_or(len).min(len))?;
    let from = boundary(&buf, from.unwrap_or(0).min(to))?;
    Ok(Text::Rope(buf.text.clone(), from, to))
}

// One clipboard for the whole run: on X11 and Wayland whoever copies keeps serving the text, and
// dropping it loses what was copied.
fn clipboard_table(lua: &Lua, host: Rc<Host>) -> LuaResult<LuaTable> {
    fn with<T>(
        host: &Host,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<T, String> {
        let mut clipboard = host.clipboard.borrow_mut();
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        f(clipboard.as_mut().expect("just made")).map_err(|e| e.to_string())
    }
    let t = lua.create_table()?;
    let reader = host.clone();
    t.set(
        "get",
        lua.create_function(move |_, ()| {
            Ok(match with(&reader, |c| c.get_text()) {
                Ok(text) => (Some(text), None),
                Err(e) => (None, Some(e)),
            })
        })?,
    )?;
    t.set(
        "set",
        lua.create_function(move |_, text: LuaValue| {
            let Ok(text) = String::from_utf8(text_of(text, "clipboard.set")?.chunks().concat()) else {
                return Ok((None, Some("not utf-8".to_string())));
            };
            Ok(match with(&host, |c| c.set_text(text)) {
                Ok(()) => (Some(true), None),
                Err(e) => (None, Some(e)),
            })
        })?,
    )?;
    Ok(t)
}

// A tab has to reach a stop.
// Whether the terminal draws a grapheme in one cell group, as the screen said when the run started.
pub(crate) struct Clusters(pub(crate) bool);

// Without a screen nothing is drawn, so columns follow Unicode.
pub(crate) fn clusters(lua: &Lua) -> bool {
    lua.app_data_ref::<Clusters>().is_none_or(|c| c.0)
}

pub(crate) fn tab_width(width: usize) -> LuaResult<usize> {
    if width == 0 {
        return Err(LuaError::runtime("tab width must be at least 1"));
    }
    Ok(width)
}

// The properties that apply to `path` as written, values lowercased as the spec reads them; which
// one wins over what the file already uses is the config's call.
fn editorconfig(lua: &Lua, path: String) -> LuaResult<(Option<LuaTable>, Option<String>)> {
    let mut properties = match ec4rs::properties_of(&path) {
        Ok(properties) => properties,
        Err(e) => return Ok((None, Some(e.to_string()))),
    };
    properties.use_fallbacks();
    let t = lua.create_table()?;
    for (key, value) in &properties {
        t.set(key, value.to_lowercase().into_str())?;
    }
    Ok((Some(t), None))
}

pub(crate) fn event_table(lua: &Lua, event: Event) -> LuaResult<LuaTable> {
    match event {
        Event::Input(Input::Key(key)) => key_table(lua, key),
        Event::Input(Input::Mouse(mouse)) => mouse_table(lua, mouse),
        Event::Input(Input::Resize(w, h)) => {
            let t = lua.create_table()?;
            t.set("kind", "resize")?;
            t.set("w", w)?;
            t.set("h", h)?;
            Ok(t)
        }
        Event::Input(Input::Signal(name)) => {
            let t = lua.create_table()?;
            t.set("kind", "signal")?;
            t.set("name", name)?;
            Ok(t)
        }
        Event::Posted(table) => Ok(table),
        Event::Failure(message) => {
            let t = lua.create_table()?;
            t.set("kind", "error")?;
            t.set("message", message)?;
            Ok(t)
        }
    }
}

fn mouse_table(lua: &Lua, event: MouseEvent) -> LuaResult<LuaTable> {
    let button = |b: MouseButton| match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
    };
    let (action, button, direction) = match event.kind {
        MouseEventKind::Down(b) => ("press", Some(button(b)), None),
        MouseEventKind::Up(b) => ("release", Some(button(b)), None),
        MouseEventKind::Drag(b) => ("drag", Some(button(b)), None),
        MouseEventKind::Moved => ("move", None, None),
        MouseEventKind::ScrollUp => ("scroll", None, Some("up")),
        MouseEventKind::ScrollDown => ("scroll", None, Some("down")),
        MouseEventKind::ScrollLeft => ("scroll", None, Some("left")),
        MouseEventKind::ScrollRight => ("scroll", None, Some("right")),
    };
    let t = lua.create_table()?;
    t.set("kind", "mouse")?;
    t.set("action", action)?;
    t.set("button", button)?;
    t.set("direction", direction)?;
    t.set("x", event.column)?;
    t.set("y", event.row)?;
    t.set("shift", event.modifiers.contains(KeyModifiers::SHIFT))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;
    Ok(t)
}

fn key_table(lua: &Lua, event: KeyEvent) -> LuaResult<LuaTable> {
    let (code, ch): (String, Option<char>) = match event.code {
        KeyCode::Char(' ') => ("space".into(), Some(' ')),
        KeyCode::Char(c) => ("char".into(), Some(c)),
        KeyCode::Enter => ("enter".into(), None),
        KeyCode::Esc => ("esc".into(), None),
        KeyCode::Backspace => ("backspace".into(), None),
        KeyCode::Delete => ("del".into(), None),
        KeyCode::Insert => ("ins".into(), None),
        KeyCode::Tab | KeyCode::BackTab => ("tab".into(), None),
        KeyCode::Left => ("left".into(), None),
        KeyCode::Right => ("right".into(), None),
        KeyCode::Up => ("up".into(), None),
        KeyCode::Down => ("down".into(), None),
        KeyCode::Home => ("home".into(), None),
        KeyCode::End => ("end".into(), None),
        KeyCode::PageUp => ("pageup".into(), None),
        KeyCode::PageDown => ("pagedown".into(), None),
        KeyCode::F(n) => (format!("f{n}"), None),
        _ => ("unknown".into(), None),
    };

    let t = lua.create_table()?;
    t.set("kind", "key")?;
    t.set("code", code)?;
    t.set("ch", ch.map(String::from))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;
    t.set(
        "shift",
        event.modifiers.contains(KeyModifiers::SHIFT) || event.code == KeyCode::BackTab,
    )?;
    Ok(t)
}

fn buf_table(lua: &Lua) -> LuaResult<LuaTable> {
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

fn selection_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set(
        "new",
        lua.create_function(|_, buf: LuaUserDataRef<LuaBuffer>| {
            let selection = Selection::new(&mut borrow_mut(&buf)?.pins, 0);
            Ok(LuaSelection {
                buf: buf.0.clone(),
                selection: RefCell::new(selection),
            })
        })?,
    )?;
    Ok(t)
}

fn splice_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set(
        "new",
        lua.create_function(|_, (p, q, text): (usize, usize, String)| {
            if p > q {
                return Err(LuaError::runtime(format!(
                    "splice.new: p ({p}) must be <= q ({q})"
                )));
            }
            Ok(LuaSplice { splice: Splice::new(p, q, text), from: None })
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
            Ok(LuaVersion { buf: buf.id, n: buf.version })
        });
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        crate::marks::add_methods(methods);

        methods.add_method(
            "apply",
            |_,
             this,
             (splices, by): (
                Vec<LuaUserDataRef<LuaSplice>>,
                Option<LuaUserDataRef<LuaSelection>>,
            )| {
                let mut buf = borrow_mut(this)?;
                let batch: Vec<Splice> = splices.iter().map(|s| s.splice.clone()).collect();
                for s in &batch {
                    boundary(&buf, s.p())?;
                    boundary(&buf, s.q())?;
                }
                if !is_batch(&batch) {
                    return Err(LuaError::runtime(
                        "buf:apply: the splices of a batch overlap",
                    ));
                }
                let mut back = Vec::new();
                for (i, s) in splices.iter().enumerate() {
                    let Some(from) = &s.from else { continue };
                    if from.buf != buf.id {
                        return Err(LuaError::runtime("buf:apply: an inverse of another buffer"));
                    }
                    if from.version != buf.version {
                        return Err(LuaError::runtime("buf:apply: the inverse is older than the text"));
                    }
                    back.extend(from.back.iter().map(|&b| Back { splice: i, ..b }));
                }
                let version = buf.apply(&batch, by.map(|sel| sel.selection.borrow().author()), &back);
                Ok(version.map(|n| LuaVersion { buf: buf.id, n }))
            },
        );

        methods.add_method("inverse", |_, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
            let buf = this.0.borrow();
            let versions = versions_of(&buf, &versions, "buf:inverse")?;
            let (splices, back) = buf.inverse(&versions).map_err(|e| missing(e, "buf:inverse"))?;
            Ok(splices
                .into_iter()
                .enumerate()
                .map(|(i, splice)| LuaSplice {
                    splice,
                    from: Some(Inverse {
                        buf: buf.id,
                        version: buf.version,
                        back: back.iter().filter(|b| b.splice == i).copied().collect(),
                    }),
                })
                .collect::<Vec<_>>())
        });

        methods.add_method(
            "map",
            |_, this, (pos, v, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
                let buf = this.0.borrow();
                let v = versions_of(&buf, &[v], "buf:map")?[0];
                let gravity = match gravity.as_str() {
                    "left" => Gravity::Left,
                    "right" => Gravity::Right,
                    other => return Err(LuaError::runtime(format!("buf:map: gravity is 'left' or 'right', not '{other}'"))),
                };
                buf.map(pos, v, gravity).map_err(|e| missing(e, "buf:map"))
            },
        );

        methods.add_method("forget", |_, this, v: LuaUserDataRef<LuaVersion>| {
            let mut buf = borrow_mut(this)?;
            let v = versions_of(&buf, &[v], "buf:forget")?[0];
            buf.forget(v);
            Ok(())
        });

        methods.add_method("replace", |_, this, source: LuaValue| {
            let bytes = text_of(source, "buf:replace")?.chunks().concat();
            Ok(match borrow_mut(this)?.replace(&bytes) {
                Ok(()) => (Some(true), None),
                Err(e) => (None, Some(e.to_string())),
            })
        });

        methods.add_method("col_of", |lua, this, (pos, tw): (usize, usize)| {
            let buf = this.0.borrow();
            let pos = boundary(&buf, pos)?;
            Ok(column_of(&buf.text.slice(..), pos, tab_width(tw)?, clusters(lua)))
        });

        methods.add_method(
            "byte_of",
            |lua, this, (line, col, tw): (usize, usize, usize)| {
                let buf = this.0.borrow();
                Ok(byte_at(&buf.text.slice(..), line, col, tab_width(tw)?, clusters(lua)))
            },
        );

        methods.add_method("len", |_, this, ()| Ok(this.0.borrow().text.len()));

        methods.add_method("line_ending", |_, this, ()| {
            Ok(style::line_ending(&this.0.borrow().text.slice(..)))
        });

        methods.add_method("indent", |lua, this, ()| {
            let Some(indent) = style::indent(&this.0.borrow().text.slice(..)) else {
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
            Ok(style::ends_with_newline(&this.0.borrow().text.slice(..)))
        });

        methods.add_method("line_count", |_, this, ()| {
            Ok(last_navigable_line(&this.0.borrow().text.slice(..)) + 1)
        });

        methods.add_method("char", |_, this, pos: usize| {
            let buf = this.0.borrow();
            if pos >= buf.text.len() {
                return Ok(String::new());
            }
            Ok(buf.text.char(boundary(&buf, pos)?).to_string())
        });

        methods.add_method("slice", |_, this, (from, to): (usize, usize)| {
            let buf = this.0.borrow();
            let to = boundary(&buf, to.min(buf.text.len()))?;
            let from = boundary(&buf, from.min(to))?;
            Ok(buf.text.slice(from..to).to_string())
        });

        methods.add_method("line", |_, this, n: usize| {
            let buf = this.0.borrow();
            if n >= buf.text.len_lines(LINES) {
                return Ok(String::new());
            }
            let line: String = buf
                .text
                .line(n, LINES)
                .chars()
                .take_while(|&c| c != '\n')
                .collect();
            Ok(line.trim_end_matches('\r').to_string())
        });

        methods.add_method("bol", |_, this, n: usize| {
            Ok(move_to_line(&this.0.borrow().text.slice(..), n))
        });

        methods.add_method("eol", |_, this, n: usize| {
            let buf = this.0.borrow();
            let text = buf.text.slice(..);
            Ok(move_line_end(&text, move_to_line(&text, n)))
        });

        // At EOF after a final newline the cursor sits on the empty last line, not the one before.
        methods.add_method("line_at", |_, this, pos: usize| {
            let buf = this.0.borrow();
            let len = buf.text.len();
            if len == 0 {
                return Ok(0);
            }
            if pos >= len {
                let last = buf.text.byte(len - 1);
                if last == b'\n' || last == b'\r' {
                    return Ok(buf.text.len_lines(LINES) - 1);
                }
                return Ok(buf.text.byte_to_line_idx(len - 1, LINES));
            }
            Ok(buf.text.byte_to_line_idx(boundary(&buf, pos)?, LINES))
        });

        methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
            let buf = this.0.borrow();
            if pos >= buf.text.len() {
                return Ok("eol");
            }
            Ok(match char_class(buf.text.char(boundary(&buf, pos)?), word.as_deref().unwrap_or("")) {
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

        methods.add_method("doc_end", |_, this, ()| {
            Ok(move_doc_end(&this.0.borrow().text.slice(..), 0))
        });
    }
}

fn add_kernel<M: LuaUserDataMethods<LuaBuffer>>(
    methods: &mut M,
    name: &str,
    kernel: fn(&RopeSlice, usize) -> usize,
) {
    methods.add_method(name, move |_, this, pos: usize| {
        let buf = this.0.borrow();
        Ok(kernel(&buf.text.slice(..), boundary(&buf, pos)?))
    });
}

// Ropey 2 panics on offsets inside a char; a script gets a Lua error instead.
pub(crate) fn boundary(buf: &Buffer, pos: usize) -> LuaResult<usize> {
    if pos <= buf.text.len() && buf.text.is_char_boundary(pos) {
        Ok(pos)
    } else {
        Err(LuaError::runtime(format!(
            "position {pos} is not a char boundary"
        )))
    }
}

// A nested edit on the same buffer is a Lua error instead of a RefCell panic.
pub(crate) fn borrow_mut(this: &LuaBuffer) -> LuaResult<RefMut<'_, Buffer>> {
    this.0
        .try_borrow_mut()
        .map_err(|_| LuaError::runtime("the buffer is already being edited"))
}

// Opaque like the version: Lua compares it and nothing else. A file that isn't there is false.
pub(crate) struct LuaStamp(pub(crate) Stamp);

impl LuaUserData for LuaStamp {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(
            LuaMetaMethod::Eq,
            |_, this, other: LuaUserDataRef<LuaStamp>| Ok(this.0 == other.0),
        );
    }
}

pub(crate) fn stamp_value(lua: &Lua, stamp: Option<Stamp>) -> LuaResult<LuaValue> {
    match stamp {
        Some(stamp) => LuaStamp(stamp).into_lua(lua),
        None => Ok(LuaValue::Boolean(false)),
    }
}

pub(crate) fn stamp_of(value: LuaValue, what: &str) -> LuaResult<Option<Stamp>> {
    match value {
        LuaValue::Boolean(false) => Ok(None),
        LuaValue::UserData(ud) if ud.is::<LuaStamp>() => Ok(Some(ud.borrow::<LuaStamp>()?.0)),
        _ => Err(LuaError::runtime(format!(
            "{what} must be a stamp or false"
        ))),
    }
}

// Opaque on purpose: Lua compares it and nothing else, so it can become a CRDT frontier. It names
// its buffer, so a version of one is never taken for a version of another.
struct LuaVersion {
    buf: BufferId,
    n: u64,
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(
            LuaMetaMethod::Eq,
            |_, this, other: LuaUserDataRef<LuaVersion>| Ok(this.buf == other.buf && this.n == other.n),
        );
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

// A live selection: its pins sit in the buffer, and what Lua reads is spans as they are now.
struct LuaSelection {
    buf: Rc<RefCell<Buffer>>,
    selection: RefCell<Selection>,
}

impl LuaSelection {
    fn spans(&self) -> (Vec<Span>, usize) {
        let buf = self.buf.borrow();
        self.selection
            .borrow()
            .spans(&buf.pins, &buf.text.slice(..))
    }
}

impl LuaUserData for LuaSelection {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("buf", |_, this| Ok(LuaBuffer(this.buf.clone())));
        fields.add_field_method_get("ranges", |lua, this| {
            this.spans()
                .0
                .iter()
                .map(|s| range_table(lua, s.anchor, s.head))
                .collect::<LuaResult<Vec<_>>>()
        });
        fields.add_field_method_get("primary", |_, this| Ok(this.spans().1 + 1));
    }

    // The old ranges give their pins back as they are dropped.
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method(
            "set",
            |_, this, (ranges, primary): (Vec<LuaTable>, Option<usize>)| {
                if ranges.is_empty() {
                    return Err(LuaError::runtime("sel:set: at least one range required"));
                }
                let mut buf = this
                    .buf
                    .try_borrow_mut()
                    .map_err(|_| LuaError::runtime("sel:set: the buffer is being edited"))?;
                let mut spans = Vec::with_capacity(ranges.len());
                for r in &ranges {
                    let span = Span {
                        anchor: r.get("anchor")?,
                        head: r.get("head")?,
                    };
                    boundary(&buf, span.anchor)?;
                    boundary(&buf, span.head)?;
                    spans.push(span);
                }
                this.selection.borrow_mut().set(
                    &mut buf.pins,
                    &spans,
                    primary.unwrap_or(1).saturating_sub(1),
                );
                Ok(())
            },
        );
    }
}

fn range_table(lua: &Lua, anchor: usize, head: usize) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set("anchor", anchor)?;
    t.set("head", head)?;
    Ok(t)
}

// A splice, and when `buf:inverse` made it, the pins it brings back and the text it was made for.
struct LuaSplice {
    splice: Splice,
    from: Option<Inverse>,
}

struct Inverse {
    buf: BufferId,
    version: u64,
    back: Vec<Back>,
}

impl LuaUserData for LuaSplice {}
