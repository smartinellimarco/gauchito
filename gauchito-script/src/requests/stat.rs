use std::path::Path;

use mlua::prelude::*;

use gauchito_core::disk;

use super::stamp::stamp_answer;
use super::worker::worker;
use super::{Answer, failed};
use crate::ScriptRuntime;

// Under the folder's lock, so it never answers in the middle of a write.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let host = rt.host.clone();
    let waiting = co.clone();

    rt.host.work(&waiting, async move {
        let stamp = worker(move || {
            let real = disk::resolve(Path::new(&path))?;
            disk::locked(&real, || disk::stamp(&real))
        })
        .await;
        let answer = match stamp {
            Ok(stamp) => stamp_answer(stamp),
            Err(e) => failed(e),
        };
        host.answer(co, answer);
    });

    Ok(None)
}
