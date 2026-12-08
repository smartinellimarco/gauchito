use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::prelude::*;
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};

use super::Answer;
use super::stamp::{self, stamp_of};
use crate::{Host, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let since = stamp_of(request.get("since")?, "changed: since")?;
    let host = rt.host.clone();

    rt.host.wait(co, async move { changed(&host, path, since).await });

    Ok(None)
}

async fn changed(host: &Rc<Host>, path: String, since: Option<Stamp>) -> Answer {
    let resolved = spawn_blocking(move || disk::resolve(Path::new(&path)).map(|real| (real.is_dir(), real)))
        .await
        .expect("the work on a blocking thread never panics");

    let (is_dir, real) = match resolved {
        Ok(resolved) => resolved,
        Err(e) => return Answer::failed(e.to_string()),
    };
    let watched = if is_dir { real.as_path() } else { real.parent().unwrap_or(&real) };
    let _watching = match Watching::new(host, watched) {
        Ok(watching) => watching,
        Err(e) => return Answer::failed(e.to_string()),
    };

    loop {
        let mut change = std::pin::pin!(host.files.changes.notified());

        change.as_mut().enable();

        let looked = real.clone();
        let stamp = spawn_blocking(move || disk::locked(&looked, || disk::stamp(&looked)))
            .await
            .expect("the work on a blocking thread never panics");

        let now = match stamp {
            Ok(now) => now,
            Err(_) => {
                change.await;

                continue;
            }
        };

        if now != since && !host.files.writing() {
            return stamp::answer(now);
        }

        change.await;
    }
}

struct Watching {
    host: Rc<Host>,
    dir: PathBuf,
}

impl Watching {
    fn new(host: &Rc<Host>, dir: &Path) -> LuaResult<Watching> {
        let dir = dir.to_path_buf();
        let mut watcher = host.files.watcher.borrow_mut();

        if watcher.is_none() {
            *watcher = Some(start_watcher(host.clone())?);
        }

        if let Some(watcher) = watcher.as_mut() {
            watcher.watch(&dir).map_err(LuaError::external)?;
        }

        host.wake.notify_one();

        Ok(Watching { host: host.clone(), dir })
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(watcher) = self.host.files.watcher.borrow_mut().as_mut() {
            watcher.unwatch(&self.dir);
        }
    }
}

fn start_watcher(host: Rc<Host>) -> LuaResult<disk::Watcher> {
    let (changes, mut rx) = mpsc::unbounded_channel();
    let watcher = disk::Watcher::new(move || {
        let _ = changes.send(());
    })
    .map_err(LuaError::external)?;
    tokio::task::spawn_local(async move {
        while rx.recv().await.is_some() {
            host.files.recheck();
        }
    });

    Ok(watcher)
}
