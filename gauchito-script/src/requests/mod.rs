mod cancel;
mod changed;
mod editorconfig;
mod entries;
mod grep;
mod input;
mod r#match;
mod post;
mod read;
mod request;
mod run;
mod search;
mod sleep;
mod stamp;
mod stat;
mod suspend;
mod walk;
mod write;

pub(crate) use request::Request;
pub(crate) use walk::filter_of;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::ports;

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
            if self.host.scheduler.holds(&other) || !fresh(&other) {
                return Err(LuaError::runtime("a coroutine starts once: that one already ran"));
            }

            self.host.scheduler.start(other);

            return Ok(Some(Answer::nothing()));
        }

        let LuaValue::Table(table) = request else {
            return Err(LuaError::runtime(format!("unknown request: {}", request.to_string()?)));
        };
        let request = Request::new(table)?;
        let Some((_, handler)) = REQUESTS.iter().find(|(name, _)| *name == request.name()) else {
            return Err(LuaError::runtime(format!("unknown request: {}", request.name())));
        };

        handler(self, co, &request)
    }
}

type Handler = fn(&ScriptRuntime, LuaThread, &Request) -> LuaResult<Option<Answer>>;

pub(crate) const REQUESTS: &[(&str, Handler)] = &[
    ("input", input::ask),
    ("post", post::ask),
    ("cancel", cancel::ask),
    ("suspend", suspend::ask),
    ("sleep", sleep::ask),
    ("read", read::ask),
    ("write", write::ask),
    ("stat", stat::ask),
    ("mkdir", entries::mkdir),
    ("rename", entries::rename),
    ("copy", entries::copy),
    ("remove", entries::remove),
    ("editorconfig", editorconfig::ask),
    ("changed", changed::ask),
    ("run", run::ask),
    ("spawn", ports::spawn),
    ("send", ports::send),
    ("recv", ports::recv),
    ("close", ports::close),
    ("kill", ports::kill),
    ("watch", ports::watch),
    ("listen", ports::listen),
    ("connect", ports::connect),
    ("walk", walk::ask),
    ("search", search::ask),
    ("match", r#match::ask),
    ("grep", grep::ask),
];

fn fresh(co: &LuaThread) -> bool {
    let yielded = unsafe { mlua::ffi::lua_status(co.state()) } == mlua::ffi::LUA_YIELD;

    co.is_resumable() && !yielded
}
