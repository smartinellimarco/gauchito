mod buf;
mod clipboard;
mod frame;
mod matcher;
mod mouse;
mod ns;
mod os;
mod selection;
mod splice;
mod width;

use std::rc::Rc;

use mlua::prelude::*;

use crate::Host;

pub(crate) use buf::{LuaBuffer, boundary, text_of};
pub(crate) use matcher::LuaMatcher;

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
    gauchito.set("buf", buf::table(lua)?)?;
    gauchito.set("selection", selection::table(lua)?)?;
    gauchito.set("splice", splice::table(lua)?)?;
    gauchito.set("ns", ns::function(lua)?)?;
    gauchito.set("cwd", std::env::current_dir()?.to_string_lossy().into_owned())?;
    gauchito.set("clipboard", clipboard::table(lua, host.clone())?)?;
    gauchito.set("matcher", matcher::table(lua)?)?;
    gauchito.set("width", width::function(lua)?)?;
    gauchito.set("mouse", mouse::function(lua, host.clone())?)?;
    gauchito.set("frame", frame::function(lua, host)?)?;
    lua.set_named_registry_value("gauchito", &gauchito)?;

    let globals = lua.globals();
    let env = lua.create_table()?;

    for name in ALLOWED {
        env.set(*name, globals.get::<LuaValue>(*name)?)?;
    }

    env.set("os", os::table(lua, globals.get("os")?)?)?;
    env.set("gauchito", gauchito)?;

    Ok(env)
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
