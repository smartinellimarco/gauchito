mod cancel;
mod changed;
mod editorconfig;
mod entries;
mod grep;
mod input;
mod r#match;
mod post;
mod read;
mod run;
mod search;
mod sleep;
mod stamp;
mod stat;
mod suspend;
mod walk;
mod write;

pub(crate) use input::event_table;
pub(crate) use walk::filter_of;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::objects::known;
use crate::ports::{self, LuaPort};

pub(crate) use stamp::parse as parse_stamp;

type Make = dyn FnOnce(&Lua) -> LuaResult<LuaMultiValue>;

pub(crate) struct Answer(Box<Make>);

impl Answer {
    pub(crate) fn of(make: impl FnOnce(&Lua) -> LuaResult<LuaMultiValue> + 'static) -> Answer {
        Answer(Box::new(make))
    }

    pub(crate) fn table(make: impl FnOnce(&Lua) -> LuaResult<LuaTable> + 'static) -> Answer {
        Answer::of(move |lua| make(lua)?.into_lua_multi(lua))
    }

    pub(crate) fn value(value: impl IntoLuaMulti + 'static) -> Answer {
        Answer::of(move |lua| value.into_lua_multi(lua))
    }

    pub(crate) fn nothing() -> Answer {
        Answer::value(())
    }

    pub(crate) fn done() -> Answer {
        Answer::value(true)
    }

    pub(crate) fn failed(message: impl Into<String>) -> Answer {
        Answer::value((LuaNil, message.into()))
    }

    pub(crate) fn into_lua(self, lua: &Lua) -> LuaResult<LuaMultiValue> {
        (self.0)(lua)
    }
}

impl ScriptRuntime {
    pub(crate) fn ask(&self, co: LuaThread, request: LuaValue) -> LuaResult<Option<Answer>> {
        if let LuaValue::Thread(other) = request {
            if self.started.contains_key(&other)? || !fresh(&other) {
                return Err(LuaError::runtime("a coroutine starts once: that one already ran"));
            }

            self.started.set(&other, true)?;

            self.host.ready.borrow_mut().push_back((other, Answer::nothing()));

            return Ok(Some(Answer::nothing()));
        }

        let LuaValue::Table(request) = request else {
            return Err(LuaError::runtime(format!("unknown request: {}", request.to_string()?)));
        };
        let name: Option<String> = request.get(1)?;
        let Some(name) = name else {
            return Err(LuaError::runtime("unknown request: a table without a name"));
        };

        known(&request, &name, options(&name))?;

        match name.as_str() {
            "input" => input::ask(self, co, &request),
            "post" => post::ask(self, &request),
            "cancel" => cancel::ask(self, co, &request),
            "suspend" => suspend::ask(self),
            "sleep" => sleep::ask(self, co, &request),
            "read" => read::ask(self, co, &request),
            "write" => write::ask(self, co, &request),
            "stat" => stat::ask(self, co, &request),
            "mkdir" => entries::mkdir(self, co, &request),
            "rename" => entries::rename(self, co, &request),
            "copy" => entries::copy(self, co, &request),
            "remove" => entries::remove(self, co, &request),
            "editorconfig" => editorconfig::ask(self, co, &request),
            "changed" => changed::ask(self, co, &request),
            "run" => run::ask(self, co, &request),
            "spawn" => ports::spawn(&request),
            "send" => LuaPort::of(&request)?.send(self, co, &request),
            "recv" => LuaPort::of(&request)?.recv(self, co, &request),
            "close" => LuaPort::of(&request)?.close(self, co),
            "kill" => LuaPort::of(&request)?.kill(),
            "watch" => ports::watch(self, co, &request),
            "listen" => ports::listen(&request),
            "connect" => ports::connect(self, co, &request),
            "walk" => walk::ask(self, co, &request),
            "search" => search::ask(self, co, &request),
            "match" => r#match::ask(self, co, &request),
            "grep" => grep::ask(self, co, &request),
            _ => Err(LuaError::runtime(format!("unknown request: {name}"))),
        }
    }
}

fn options(name: &str) -> &'static [&'static str] {
    match name {
        "input" => &["only", "timeout"],
        "read" => &["buffer"],
        "write" => &["expected", "force", "parents"],
        "mkdir" | "rename" | "copy" => &["parents"],
        "changed" => &["since"],
        "run" => &["input", "cwd", "env"],
        "spawn" => &["cwd", "env", "stderr"],
        "recv" => &["upto", "n"],
        "watch" => &["depth", "ignore", "skip_hidden", "exclude"],
        "walk" => &["depth", "ignore", "skip_hidden", "exclude", "into"],
        "grep" => &["depth", "ignore", "skip_hidden", "exclude", "skip_binary", "into"],
        _ => &[],
    }
}

fn fresh(co: &LuaThread) -> bool {
    let yielded = unsafe { mlua::ffi::lua_status(co.state()) } == mlua::ffi::LUA_YIELD;

    co.is_resumable() && !yielded
}
