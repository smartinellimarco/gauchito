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

use std::process::Output;

use mlua::prelude::*;
use ropey::Rope;

use gauchito_core::disk::{self, Stamp};
use gauchito_core::{Buffer, fuzzy};

use crate::objects::{LuaBuffer, LuaChannel, LuaProcess, LuaWatch};
use crate::{Event, ScriptRuntime};

use stamp::LuaStamp;

#[cfg(test)]
pub(crate) use stamp::stamp_of;

// What a request answers, before it crosses into Lua.
pub(crate) enum Answer {
    Nothing,
    Done,
    Failed(String),
    Event(Event),
    Read(Vec<u8>, Stamp),
    Opened(Rope, Stamp),
    // None: the file isn't there.
    Stamp(Option<Stamp>),
    Ran(Output),
    Process(LuaProcess),
    Received(Vec<u8>),
    Value(LuaValue),
    Watch(LuaWatch),
    Changes(Vec<(std::path::PathBuf, disk::Change)>),
    Paths(Vec<String>),
    Spans(Vec<(usize, usize)>),
    Matches(Vec<fuzzy::Hit>, usize),
    Lines(Vec<disk::Hit>),
    Properties(Vec<(String, String)>),
}

impl ScriptRuntime {
    // What touches the world, in the order `gauchito.lua` lists it. None: `co` waits for its answer.
    // Some: it goes on at once. A coroutine yielded starts in the background.
    pub(crate) fn ask(&self, co: LuaThread, request: LuaValue) -> LuaResult<Option<Answer>> {
        if let LuaValue::Thread(other) = request {
            self.host.ready.borrow_mut().push_back((other, Answer::Nothing));
            return Ok(Some(Answer::Nothing));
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

impl Answer {
    pub(crate) fn into_lua(self, lua: &Lua) -> LuaResult<LuaMultiValue> {
        match self {
            Answer::Nothing => Ok(LuaMultiValue::new()),
            Answer::Done => true.into_lua_multi(lua),
            Answer::Failed(message) => (LuaNil, message).into_lua_multi(lua),
            Answer::Event(event) => input::event_table(lua, event)?.into_lua_multi(lua),
            Answer::Read(bytes, stamp) => (lua.create_string(&bytes)?, LuaStamp(stamp)).into_lua_multi(lua),
            Answer::Opened(text, stamp) => {
                let buf = LuaBuffer::new(Buffer::from_rope(text));
                (buf, LuaStamp(stamp)).into_lua_multi(lua)
            }
            Answer::Stamp(stamp) => stamp::value(lua, stamp)?.into_lua_multi(lua),
            Answer::Ran(output) => run::output_table(lua, output)?.into_lua_multi(lua),
            Answer::Process(process) => process.into_lua_multi(lua),
            Answer::Received(bytes) => lua.create_string(&bytes)?.into_lua_multi(lua),
            Answer::Value(value) => value.into_lua_multi(lua),
            Answer::Watch(watch) => watch.into_lua_multi(lua),
            Answer::Changes(batch) => watch::changes_table(lua, batch)?.into_lua_multi(lua),
            Answer::Paths(paths) => paths.into_lua_multi(lua),
            Answer::Spans(spans) => search::spans_table(lua, spans)?.into_lua_multi(lua),
            Answer::Matches(hits, total) => (r#match::hits_table(lua, hits)?, total).into_lua_multi(lua),
            Answer::Lines(hits) => grep::lines_table(lua, hits)?.into_lua_multi(lua),
            Answer::Properties(properties) => editorconfig::properties_table(lua, properties)?.into_lua_multi(lua),
        }
    }
}
