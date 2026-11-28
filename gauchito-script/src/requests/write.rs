use std::path::Path;

use mlua::prelude::*;

use gauchito_core::disk;

use super::stamp::{stamp_answer, stamp_of};
use super::worker::worker;
use super::{Answer, failed, flag};
use crate::ScriptRuntime;
use crate::objects::Text;

// Never cancelled: stopping halfway is the half-written file this exists to prevent.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let text = Text::read(request.get(3)?, "write")?;
    let force = flag(request, "force")?;
    let parents = flag(request, "parents")?;
    let expected = match request.get::<LuaValue>("expected")? {
        LuaNil if force => None,
        LuaNil => return Err(LuaError::runtime("write: needs expected, or force = true")),
        value => stamp_of(value, "write: expected")?,
    };
    let host = rt.host.clone();

    host.writing.set(host.writing.get() + 1);
    tokio::task::spawn_local(async move {
        let written = worker(move || {
            let real = disk::resolve(Path::new(&path))?;
            if parents {
                disk::make_folder(&real)?;
            }
            disk::locked(&real, || disk::save(&real, &text.chunks(), expected, force))
        })
        .await;
        host.writing.set(host.writing.get() - 1);
        let answer = match written {
            Ok(stamp) => stamp_answer(Some(stamp)),
            Err(e) => failed(e),
        };
        // The answer first: its coroutine knows the new stamp before a watcher hears of it.
        host.answer(co, answer);
        host.recheck();
    });

    Ok(None)
}

impl ScriptRuntime {
    pub async fn writes_done(&self) {
        while self.host.writing.get() > 0 {
            self.woken().await;
        }
    }
}
