use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use mlua::prelude::*;

use gauchito_core::marks::Namespace;
use gauchito_core::{Buffer, Selection, Splice, paths};

use crate::Host;
use crate::objects::{LuaBuffer, LuaFrame, LuaMatcher, LuaNamespace, LuaSelection, LuaSplice, Text};
use crate::ports::{Channel, LuaPort};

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

    let dirs = lua.create_table()?;
    dirs.set("home", paths::home_dir().to_string_lossy().into_owned())?;
    dirs.set("config", paths::config_dir().to_string_lossy().into_owned())?;
    dirs.set("state", paths::state_dir().to_string_lossy().into_owned())?;
    dirs.set("cache", paths::cache_dir().to_string_lossy().into_owned())?;
    gauchito.set("dirs", dirs)?;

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

    let chan = lua.create_function(|_, ()| Ok(LuaPort::new(Channel::default())))?;
    gauchito.set("chan", chan)?;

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

    gauchito.set("json", json(lua)?)?;
    gauchito.set("toml", toml(lua)?)?;

    let languages = lua.create_function(|lua, ()| {
        let value: toml::Value = toml::from_str(LANGUAGES).map_err(LuaError::external)?;

        lua.to_value(&value)
    })?;
    gauchito.set("languages", languages)?;

    let glob = lua.create_function(|_, (pattern, path): (String, String)| {
        let glob = globset::Glob::new(&pattern).map_err(|e| LuaError::runtime(format!("glob: {e}")))?;

        Ok(glob.compile_matcher().is_match(path))
    })?;
    gauchito.set("glob", glob)?;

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

// Whether the terminal draws a grapheme in one cell group, as the screen said when the run started.
pub(crate) struct Clusters(pub(crate) bool);

impl Clusters {
    // Without a screen nothing is drawn, so columns follow Unicode.
    pub(crate) fn of(lua: &Lua) -> bool {
        match lua.app_data_ref::<Clusters>() {
            Some(clusters) => clusters.0,
            None => true,
        }
    }
}

const LANGUAGES: &str = include_str!("../languages.toml");

fn toml(lua: &Lua) -> LuaResult<LuaTable> {
    let toml = lua.create_table()?;

    let decode = lua.create_function(|lua, text: String| {
        let value: toml::Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(e) => return Ok((LuaNil, Some(e.to_string()))),
        };

        Ok((lua.to_value(&value)?, None))
    })?;
    toml.set("decode", decode)?;

    Ok(toml)
}

fn json(lua: &Lua) -> LuaResult<LuaTable> {
    let json = lua.create_table()?;

    json.set("null", lua.null())?;

    let array = lua.create_function(|lua, t: LuaTable| {
        t.set_metatable(Some(lua.array_metatable()))?;

        Ok(t)
    })?;
    json.set("array", array)?;

    let encode = lua.create_function(|_, value: LuaValue| {
        serde_json::to_string(&value).map_err(|e| LuaError::runtime(format!("json.encode: {e}")))
    })?;
    json.set("encode", encode)?;

    let decode = lua.create_function(|lua, text: LuaString| {
        let value: serde_json::Value = match serde_json::from_slice(&text.as_bytes()) {
            Ok(value) => value,
            Err(e) => return Ok((LuaNil, Some(e.to_string()))),
        };

        Ok((lua.to_value(&value)?, None))
    })?;
    json.set("decode", decode)?;

    Ok(json)
}
