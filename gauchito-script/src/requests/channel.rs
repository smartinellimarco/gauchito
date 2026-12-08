use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;
use crate::objects::LuaChannel;

pub(super) fn send(rt: &ScriptRuntime, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let channel: LuaUserDataRef<LuaChannel> = request.get(2)?;
    let value: LuaValue = request.get(3)?;
    let mut channel = channel.0.borrow_mut();

    if value.is_nil() {
        return Err(LuaError::runtime("send: nothing to send"));
    }

    if channel.closed {
        return Ok(Some(Answer::failed("closed")));
    }

    match channel.waiting() {
        Some(reader) => rt.host.answer(reader, Answer::value(value)),
        None => channel.values.push_back(value),
    }

    Ok(Some(Answer::done()))
}

pub(super) fn recv(co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let channel: LuaUserDataRef<LuaChannel> = request.get(2)?;
    let mut channel = channel.0.borrow_mut();

    if let Some(value) = channel.values.pop_front() {
        return Ok(Some(Answer::value(value)));
    }

    if channel.closed {
        return Ok(Some(Answer::nothing()));
    }

    if channel.busy() {
        return Err(LuaError::runtime("recv: another coroutine is reading"));
    }

    channel.reader = Some(co);

    Ok(None)
}

pub(super) fn close(rt: &ScriptRuntime, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let channel: LuaUserDataRef<LuaChannel> = request.get(2)?;
    let mut channel = channel.0.borrow_mut();

    channel.closed = true;

    if let Some(reader) = channel.waiting() {
        rt.host.answer(reader, Answer::nothing());
    }

    Ok(Some(Answer::done()))
}
