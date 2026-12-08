mod cancel;
mod cancel_on_drop;
mod changed;
mod channel;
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
mod spawn;
mod stamp;
mod stat;
mod suspend;
mod walk;
mod watch;
mod write;

pub(crate) use input::event_table;

use mlua::prelude::*;

use crate::ScriptRuntime;
use crate::objects::{LuaChannel, LuaWatch};

#[cfg(test)]
pub(crate) use stamp::stamp_of;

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
    // What touches the world, in the order `gauchito.lua` lists it. None: `co` waits for its answer.
    // Some: it goes on at once. A coroutine yielded starts in the background.
    pub(crate) fn ask(&self, co: LuaThread, request: LuaValue) -> LuaResult<Option<Answer>> {
        if let LuaValue::Thread(other) = request {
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
            "spawn" => spawn::spawn(&request),
            "send" if on_channel(&request)? => channel::send(self, &request),
            "send" => spawn::send(self, co, &request),
            "recv" if on_channel(&request)? => channel::recv(co, &request),
            "recv" if on_watch(&request)? => watch::recv(self, co, &request),
            "recv" => spawn::recv(self, co, &request),
            "close" if on_channel(&request)? => channel::close(self, &request),
            "close" if on_watch(&request)? => watch::close(&request),
            "close" => spawn::close(self, co, &request),
            "kill" => spawn::kill(&request),
            "watch" => watch::watch(&request),
            "walk" => walk::ask(self, co, &request),
            "search" => search::ask(self, co, &request),
            "match" => r#match::ask(self, co, &request),
            "grep" => grep::ask(self, co, &request),
            _ => Err(LuaError::runtime(format!("unknown request: {name}"))),
        }
    }
}

fn on_channel(request: &LuaTable) -> LuaResult<bool> {
    let target: LuaValue = request.get(2)?;

    match target {
        LuaValue::UserData(target) => Ok(target.is::<LuaChannel>()),
        _ => Ok(false),
    }
}

fn on_watch(request: &LuaTable) -> LuaResult<bool> {
    let target: LuaValue = request.get(2)?;

    match target {
        LuaValue::UserData(target) => Ok(target.is::<LuaWatch>()),
        _ => Ok(false),
    }
}
