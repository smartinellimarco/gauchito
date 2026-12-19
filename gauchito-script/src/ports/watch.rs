use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedReceiver;

use gauchito_core::disk::{Change, TreeWatcher};

use super::{LuaPort, Port};
use crate::requests::{Request, filter_of};
use crate::{Answer, ScriptRuntime};

struct Watch {
    watcher: RefCell<Option<TreeWatcher>>,
    changes: Arc<Mutex<UnboundedReceiver<(String, Change)>>>,
}

pub(crate) fn watch(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let dir: String = request.at(2)?;
    let filter = filter_of(request)?;

    request.finish()?;

    let (sender, changes) = tokio::sync::mpsc::unbounded_channel();

    rt.host.work(
        co,
        move |_| {
            TreeWatcher::new(Path::new(&dir), filter, move |path, change| {
                let _ = sender.send((path, change));
            })
        },
        move |watcher| {
            let watch = Watch { watcher: RefCell::new(Some(watcher)), changes: Arc::new(Mutex::new(changes)) };

            Answer::value(LuaPort::new(watch))
        },
    );

    Ok(None)
}

fn changes_table(lua: &Lua, batch: Vec<(String, Change)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for (path, change) in batch {
        let t = lua.create_table()?;
        let kind = match change {
            Change::Created => "created",
            Change::Changed => "changed",
            Change::Removed => "removed",
        };

        t.set("path", path)?;
        t.set("kind", kind)?;
        list.push(t)?;
    }

    Ok(list)
}

impl Port for Watch {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        request.finish()?;

        let Ok(mut changes) = self.changes.clone().try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };

        rt.host.scheduler.wait(co, async move {
            let Some(first) = changes.recv().await else {
                return Answer::nothing();
            };

            let mut batch = vec![first];

            while let Ok(next) = changes.try_recv() {
                batch.push(next);
            }

            Answer::table(move |lua| changes_table(lua, batch))
        });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.watcher.borrow_mut().take();

        Ok(Some(Answer::done()))
    }
}
