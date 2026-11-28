use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::{Buffer, disk, text_from_utf8};

use super::stamp::LuaStamp;
use super::worker::worker;
use super::{Answer, failed, flag};
use crate::ScriptRuntime;
use crate::objects::LuaBuffer;

// With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let buffer = flag(request, "buffer")?;
    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let read = worker(move || {
            let real = disk::resolve(Path::new(&path))?;
            let (bytes, stamp) = disk::locked(&real, || disk::read(&real))?;
            let text = if buffer { Some(text_from_utf8(&bytes)?) } else { None };
            Ok((bytes, text, stamp))
        })
        .await;
        let answer: Answer = match read {
            Ok((_, Some(text), stamp)) => Box::new(move |lua| {
                let buf = LuaBuffer(Rc::new(RefCell::new(Buffer::from_rope(text))));
                (buf, LuaStamp(stamp)).into_lua_multi(lua)
            }),
            Ok((bytes, None, stamp)) => {
                Box::new(move |lua| (lua.create_string(&bytes)?, LuaStamp(stamp)).into_lua_multi(lua))
            }
            Err(e) => failed(e),
        };
        host.answer(co, answer);
    });

    Ok(None)
}
