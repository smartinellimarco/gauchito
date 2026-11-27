use std::rc::Rc;
use std::sync::Arc;

use mlua::prelude::*;

use crate::Host;
use crate::buffer::{buf_table, ns, splice_table, text_of};
use crate::frame::LuaFrame;
use crate::selection::selection_table;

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
    gauchito.set("ns", lua.create_function(ns)?)?;
    gauchito.set("cwd", std::env::current_dir()?.to_string_lossy().into_owned())?;
    gauchito.set("clipboard", clipboard_table(lua, host.clone())?)?;
    gauchito.set("matcher", matcher_table(lua)?)?;
    gauchito.set(
        "width",
        lua.create_function(|lua, text: LuaString| Ok(gauchito_ui::width(&text.to_string_lossy(), clusters(lua))))?,
    )?;

    let screen = host.clone();

    gauchito.set(
        "mouse",
        lua.create_function(move |_, on: bool| screen.screen("mouse")?.mouse(on).map_err(LuaError::external))?,
    )?;
    gauchito.set("frame", lua.create_function(move |_, ()| LuaFrame::new(host.clone()))?)?;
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

// One clipboard for the whole run: on X11 and Wayland whoever copies keeps serving the text, and
// dropping it loses what was copied.
fn clipboard_table(lua: &Lua, host: Rc<Host>) -> LuaResult<LuaTable> {
    fn with<T>(host: &Host, f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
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

fn matcher_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set(
        "new",
        lua.create_function(|_, (items, opts): (Vec<String>, Option<LuaTable>)| {
            let paths = match opts {
                Some(opts) => opts.get::<Option<bool>>("paths")?.unwrap_or(false),
                None => false,
            };
            Ok(LuaMatcher { items: Arc::new(items), paths })
        })?,
    )?;
    Ok(t)
}

// Whether the terminal draws a grapheme in one cell group, as the screen said when the run started.
pub(crate) struct Clusters(pub(crate) bool);

// Without a screen nothing is drawn, so columns follow Unicode.
pub(crate) fn clusters(lua: &Lua) -> bool {
    lua.app_data_ref::<Clusters>().is_none_or(|c| c.0)
}

// A tab has to reach a stop.
pub(crate) fn tab_width(width: usize) -> LuaResult<usize> {
    if width == 0 {
        return Err(LuaError::runtime("tab width must be at least 1"));
    }

    Ok(width)
}
