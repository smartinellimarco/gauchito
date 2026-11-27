mod cancel;
mod changed;
mod editorconfig;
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
mod worker;
mod write;

use mlua::prelude::*;

use crate::ScriptRuntime;

#[cfg(test)]
pub(crate) use stamp::stamp_of;

// What a coroutine resumes with, made on the Lua thread once the work is done by the request that
// knows its shape.
pub(crate) type Answer = Box<dyn FnOnce(&Lua) -> LuaResult<LuaMultiValue>>;

pub(crate) fn nothing() -> Answer {
    Box::new(|_| Ok(LuaMultiValue::new()))
}

// A request that fails answers nil and the message.
fn failed(message: String) -> Answer {
    Box::new(move |lua| (LuaNil, message).into_lua_multi(lua))
}

// A request reads its table and starts its work. None: `co` parks until its answer comes; an answer:
// it goes on at once.
type Ask = fn(&ScriptRuntime, LuaThread, &LuaTable) -> LuaResult<Option<Answer>>;

// What touches the world, in the order `gauchito.lua` lists it.
const CATALOG: [(&str, Ask); 15] = [
    ("input", input::ask),
    ("post", post::ask),
    ("cancel", cancel::ask),
    ("suspend", suspend::ask),
    ("sleep", sleep::ask),
    ("read", read::ask),
    ("write", write::ask),
    ("stat", stat::ask),
    ("editorconfig", editorconfig::ask),
    ("changed", changed::ask),
    ("run", run::ask),
    ("walk", walk::ask),
    ("search", search::ask),
    ("match", r#match::ask),
    ("grep", grep::ask),
];

impl ScriptRuntime {
    // A coroutine yielded starts in the background, and the one that yielded it goes on.
    pub(crate) fn ask(&self, co: LuaThread, request: LuaValue) -> LuaResult<Option<Answer>> {
        let request = match request {
            LuaValue::Table(request) => request,
            LuaValue::Thread(other) => {
                self.host.ready.borrow_mut().push_back((other, nothing()));
                return Ok(Some(nothing()));
            }
            other => return Err(LuaError::runtime(format!("unknown request: {}", other.to_string()?))),
        };
        let name: Option<String> = request.get(1)?;
        let found = CATALOG.iter().find(|(known, _)| Some(*known) == name.as_deref());

        match found {
            Some((_, ask)) => ask(self, co, &request),
            None => Err(LuaError::runtime(format!(
                "unknown request: {}",
                name.as_deref().unwrap_or("a table without a name")
            ))),
        }
    }
}

// A field left out is false.
fn flag(request: &LuaTable, name: &str) -> LuaResult<bool> {
    Ok(request.get::<Option<bool>>(name)?.unwrap_or(false))
}
