use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::prelude::*;
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};

use super::stamp::{self, stamp_of};
use super::{Answer, Request};
use crate::{Host, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let path: String = request.at(2)?;
    let since = stamp_of(request.field("since")?, "changed: since")?;

    request.finish()?;
    let host = rt.host.clone();

    rt.host.scheduler.wait(co, async move { changed(&host, path, since).await });

    Ok(None)
}

async fn changed(host: &Rc<Host>, path: String, since: Option<Stamp>) -> Answer {
    let watched = spawn_blocking(move || disk::watched(Path::new(&path)))
        .await
        .expect("the work on a blocking thread never panics");

    let (real, folder) = match watched {
        Ok(watched) => watched,
        Err(e) => return Answer::failed(e.to_string()),
    };
    let _watching = match Watching::new(host, &folder) {
        Ok(watching) => watching,
        Err(e) => return Answer::failed(e.to_string()),
    };

    loop {
        let mut change = std::pin::pin!(host.files.changes.notified());

        change.as_mut().enable();

        if host.files.works_in(&folder) {
            change.await;

            continue;
        }

        let looked = real.clone();
        let stamp =
            spawn_blocking(move || disk::stamp(&looked)).await.expect("the work on a blocking thread never panics");

        let now = match stamp {
            Ok(now) => now,
            Err(e) => return Answer::failed(e.to_string()),
        };

        if now != since && !host.files.works_in(&folder) {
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

        host.scheduler.wake();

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
