use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mlua::prelude::*;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedReceiver;

use gauchito_core::disk::{self, Change, TreeWatcher};

use super::{LuaPort, Port};
use crate::ScriptRuntime;
use crate::requests::Answer;

struct Watch {
    watcher: RefCell<Option<TreeWatcher>>,
    changes: Arc<Mutex<UnboundedReceiver<(PathBuf, Change)>>>,
}

pub(crate) fn watch(request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let exclude: Vec<String> = request.get::<Option<Vec<String>>>("exclude")?.unwrap_or_default();

    let real = match disk::resolve(Path::new(&dir)) {
        Ok(real) => real,
        Err(e) => return Ok(Some(Answer::failed(e.to_string()))),
    };

    if !real.exists() {
        return Ok(Some(Answer::failed("missing")));
    }

    if !real.is_dir() {
        return Ok(Some(Answer::failed("is not a folder")));
    }

    let (sender, changes) = tokio::sync::mpsc::unbounded_channel();
    let watcher = TreeWatcher::new(&real, exclude, move |path, change| {
        let _ = sender.send((path, change));
    });

    let watcher = match watcher {
        Ok(watcher) => watcher,
        Err(e) => return Ok(Some(Answer::failed(e.to_string()))),
    };

    let watch = Watch { watcher: RefCell::new(Some(watcher)), changes: Arc::new(Mutex::new(changes)) };

    Ok(Some(Answer::value(LuaPort::new(watch))))
}

fn changes_table(lua: &Lua, batch: Vec<(PathBuf, Change)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;

    for (path, change) in batch {
        let t = lua.create_table()?;
        let kind = match change {
            Change::Created => "created",
            Change::Changed => "changed",
            Change::Removed => "removed",
        };

        t.set("path", path.to_string_lossy().into_owned())?;
        t.set("kind", kind)?;
        list.push(t)?;
    }

    Ok(list)
}

impl Port for Watch {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, _request: &LuaTable) -> LuaResult<Option<Answer>> {
        let Ok(mut changes) = self.changes.clone().try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };

        rt.host.wait(co, async move {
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
