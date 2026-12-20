use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use mlua::prelude::*;

use gauchito_core::marks::Namespace;
use gauchito_core::{Buffer, Selection, Splice, paths};

use crate::Host;
use crate::objects::{LuaBuffer, LuaFrame, LuaMatcher, LuaNamespace, LuaSelection, LuaSplice, LuaStamp, Text, known};
use crate::ports::{Channel, LuaPort, Stdio};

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

    let exe = std::env::current_exe()?;

    gauchito.set("exe", exe.to_string_lossy().into_owned())?;

    let cwd = std::env::current_dir()?;

    gauchito.set("cwd", cwd.to_string_lossy().into_owned())?;

    let dirs = lua.create_table()?;

    dirs.set("home", paths::home_dir().to_string_lossy().into_owned())?;
    dirs.set("config", paths::config_dir().to_string_lossy().into_owned())?;
    dirs.set("state", paths::state_dir().to_string_lossy().into_owned())?;
    dirs.set("cache", paths::cache_dir().to_string_lossy().into_owned())?;
    gauchito.set("dirs", dirs)?;

    let buffer = lua.create_function(|_, text: LuaValue| {
        let made = match text {
            LuaValue::Nil => Ok(Buffer::new()),
            text => match Text::read(text, "buffer")? {
                Text::Bytes(bytes) => Buffer::from_utf8(&bytes),
                Text::Rope(rope, from, to) => Ok(Buffer::from_rope(rope.slice(from..to).into())),
            },
        };

        match made {
            Ok(made) => Ok((Some(LuaBuffer::new(made)), None)),
            Err(e) => Ok((None, Some(e.to_string()))),
        }
    })?;

    gauchito.set("buffer", buffer)?;

    let selection = lua.create_function(|_, handle: LuaAnyUserData| {
        let buf = handle.borrow::<LuaBuffer>()?.0.clone();
        let made = Selection::new(&buf.borrow(), 0);

        Ok(LuaSelection { handle, buf, selection: RefCell::new(made) })
    })?;

    gauchito.set("selection", selection)?;

    let splice = lua.create_function(|_, (from, to, text): (usize, usize, String)| {
        if from > to {
            return Err(LuaError::runtime(format!("splice: from {from} is past to {to}")));
        }

        Ok(LuaSplice(Splice::new(from, to, text)))
    })?;

    gauchito.set("splice", splice)?;

    let namespace = lua.create_function(|_, ()| Ok(LuaNamespace(Namespace::new())))?;

    gauchito.set("namespace", namespace)?;

    let channel = lua.create_function(|_, ()| Ok(LuaPort::new(Channel::default())))?;

    gauchito.set("channel", channel)?;

    gauchito.set("stdio", LuaPort::new(Stdio::new()))?;

    let clipboard = lua.create_table()?;
    let getter = host.clone();
    let get = lua.create_function(move |_, ()| match getter.clipboard.get() {
        Ok(text) => Ok((Some(text), None)),
        Err(e) => Ok((None, Some(e))),
    })?;
    let setter = host.clone();
    let set = lua.create_function(move |_, value: LuaValue| {
        let bytes = Text::read(value, "clipboard.set")?.bytes();
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok((None, Some("not utf-8".to_string())));
        };

        match setter.clipboard.set(text) {
            Ok(()) => Ok((Some(true), None)),
            Err(e) => Ok((None, Some(e))),
        }
    })?;

    clipboard.set("get", get)?;
    clipboard.set("set", set)?;
    gauchito.set("clipboard", clipboard)?;

    let matcher = lua.create_function(|_, (items, opts): (Vec<String>, Option<LuaTable>)| {
        let mut paths = false;

        if let Some(opts) = opts {
            known(&opts, "matcher", &["paths"])?;

            let asked: Option<bool> = opts.get("paths")?;

            paths = asked == Some(true);
        }

        Ok(LuaMatcher { items: RefCell::new(Arc::new(items)), paths })
    })?;

    gauchito.set("matcher", matcher)?;

    let escape = lua.create_function(|_, text: String| Ok(gauchito_core::search::escape(&text)))?;

    gauchito.set("escape", escape)?;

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

    gauchito.set("stamp", lua.create_function(LuaStamp::parse)?)?;

    let started = Instant::now();
    let now = lua.create_function(move |_, ()| Ok(started.elapsed().as_millis() as u64))?;

    gauchito.set("now", now)?;

    let mouse_host = host.clone();
    let mouse = lua.create_function(move |_, on: bool| {
        let mut screen = mouse_host.screen("mouse")?;

        screen.mouse(on).map_err(LuaError::external)
    })?;

    gauchito.set("mouse", mouse)?;

    let size_host = host.clone();
    let size = lua.create_function(move |_, ()| {
        let screen = size_host.screen.borrow();
        let Some(screen) = screen.as_ref() else {
            return Ok((None, None));
        };
        let (w, h) = screen.size().map_err(LuaError::external)?;

        Ok((Some(w), Some(h)))
    })?;

    gauchito.set("size", size)?;

    let frame = lua.create_function(move |_, ()| LuaFrame::new(host.clone()))?;

    gauchito.set("frame", frame)?;

    lua.set_named_registry_value("gauchito", &gauchito)?;

    let globals = lua.globals();
    let env = lua.create_table()?;

    for name in ALLOWED {
        let value: LuaValue = globals.get(*name)?;

        env.set(*name, value)?;
    }

    let lua_os: LuaTable = globals.get("os")?;
    let os = lua.create_table()?;

    os.set("time", lua_os.get::<LuaFunction>("time")?)?;
    os.set("clock", lua_os.get::<LuaFunction>("clock")?)?;
    os.set("date", lua_os.get::<LuaFunction>("date")?)?;

    env.set("os", os)?;
    env.set("gauchito", gauchito)?;

    Ok(env)
}

pub(crate) struct Clusters(pub(crate) bool);

impl Clusters {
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

const DEEPEST: usize = 128;

fn is_text(value: &LuaValue, depth: usize) -> LuaResult<bool> {
    match value {
        LuaValue::String(s) => Ok(s.to_str().is_ok()),
        LuaValue::Table(t) if depth < DEEPEST => {
            for pair in t.pairs::<LuaValue, LuaValue>() {
                let (key, value) = pair?;

                if !is_text(&key, depth + 1)? || !is_text(&value, depth + 1)? {
                    return Ok(false);
                }
            }

            Ok(true)
        }
        _ => Ok(true),
    }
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
        if !is_text(&value, 0)? {
            return Err(LuaError::runtime("json.encode: a string that is not utf-8"));
        }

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
