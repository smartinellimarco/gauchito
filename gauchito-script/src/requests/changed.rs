use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::prelude::*;
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;

use gauchito_core::disk::{self, Stamp};

use super::Answer;
use super::stamp::{self, stamp_of};
use crate::{Host, ScriptRuntime};

// Answers once the file's stamp differs from `since`, right away if it already does.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let path: String = request.get(2)?;
    let since = stamp_of(request.get("since")?, "changed: since")?;
    let host = rt.host.clone();

    rt.host.wait(co, async move { changed(&host, path, since).await });

    Ok(None)
}

// Waits until the stamp differs from `since`, looking again on every change. The look is under the
// folder's lock, as a write moves the file aside for a moment, and it is armed before the look, so a
// change during it is never missed. A write's own answer goes out before anyone hears of it: while
// one is in flight this waits, and its end wakes it. A path it can't stat keeps waiting. A folder's
// stamp changes with its entries, so a folder is watched itself, and a file through its folder.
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

// The folder is watched while this lives, so a 'cancel' that drops the wait stops it too.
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

        // From here the 'changed' waits on the world, and whoever waits for work in flight hears it.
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

// The watcher tells from a thread of its own; the news crosses to this thread through a channel.
fn start_watcher(host: Rc<Host>) -> LuaResult<disk::Watcher> {
    let (changes, mut rx) = mpsc::unbounded_channel();
    let watcher = disk::Watcher::new(move || {
        // Fails only once the runtime is gone, and then nobody listens.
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
