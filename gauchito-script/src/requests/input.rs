use std::time::Duration;

use mlua::prelude::*;

use super::Request;
use crate::{Answer, Event, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let only: Option<String> = request.field("only")?;
    let timeout: Option<u64> = request.field("timeout")?;

    request.finish()?;

    if rt.host.inbox.has_reader() {
        return Err(LuaError::runtime("input: another coroutine is reading"));
    }

    let takes = only.as_deref().is_none_or(Event::from_terminal);

    if takes && let Some(screen) = rt.host.screen.borrow_mut().as_mut() {
        screen.take().map_err(LuaError::external)?;
    }

    let event = rt.host.inbox.recv(move |event| match &only {
        Some(only) => event.kind().as_deref() == Some(only.as_str()),
        None => true,
    });

    rt.host.scheduler.wait(co, async move {
        let event = match timeout {
            Some(ms) => tokio::time::timeout(Duration::from_millis(ms), event).await.ok(),
            None => Some(event.await),
        };

        match event {
            Some(Ok(event)) => Answer::table(move |lua| event.open().table(lua)),
            _ => Answer::nothing(),
        }
    });

    Ok(None)
}
