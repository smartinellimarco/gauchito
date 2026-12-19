use std::path::Path;
use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::disk::{self, Stamp};

use super::Request;
use crate::host::on_worker;
use crate::objects::LuaStamp;
use crate::{Answer, Host, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;
    let since = LuaStamp::read(request.field("since")?, "changed: since")?;

    request.finish()?;
    let host = rt.host.clone();

    rt.host.scheduler.wait(co, async move { changed(&host, path, since).await });

    Ok(None)
}

async fn changed(host: &Rc<Host>, path: String, since: Option<Stamp>) -> Answer {
    let (real, folder) = match on_worker(move |_| disk::watched(Path::new(&path))).await {
        Ok(watched) => watched,
        Err(e) => return Answer::failed(e.to_string()),
    };
    let _watching = match host.files.watch(&folder) {
        Ok(watching) => watching,
        Err(e) => return Answer::failed(e.to_string()),
    };

    host.scheduler.wake();

    loop {
        let mut change = std::pin::pin!(host.files.changed());

        change.as_mut().enable();

        if host.files.works_in(&folder) {
            change.await;

            continue;
        }

        let looked = real.clone();

        let now = match on_worker(move |_| disk::stamp(&looked)).await {
            Ok(now) => now,
            Err(e) => return Answer::failed(e.to_string()),
        };

        if now != since && !host.files.works_in(&folder) {
            return LuaStamp::answer(now);
        }

        change.await;
    }
}
