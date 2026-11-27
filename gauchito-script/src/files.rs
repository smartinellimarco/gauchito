use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::prelude::*;
use notify::Watcher;
use tokio::sync::{Notify, mpsc};

use gauchito_core::disk::{self, Stamp};
use gauchito_core::text_from_utf8;

use crate::lua::Text;
use crate::{Answer, Host, ScriptRuntime};

#[derive(Default)]
pub(crate) struct Files {
    pub(crate) writing: Cell<usize>,
    // Wakes every 'changed' to look again: a watcher event, or the end of a write.
    changes: Notify,
    pub(crate) watched: RefCell<HashMap<PathBuf, usize>>,
    watcher: RefCell<Option<notify::RecommendedWatcher>>,
}

impl Host {
    fn recheck(&self) {
        self.files.changes.notify_waiters();
    }
}

// The file's folder is watched while this lives, so a 'cancel' that drops the wait stops it too.
struct Watching {
    host: Rc<Host>,
    dir: PathBuf,
}

impl Watching {
    fn new(host: &Rc<Host>, path: &Path) -> LuaResult<Watching> {
        let dir = path.parent().unwrap_or(path).to_path_buf();
        let mut watched = host.files.watched.borrow_mut();
        let count = watched.entry(dir.clone()).or_insert(0);

        if *count == 0 {
            let mut watcher = host.files.watcher.borrow_mut();
            if watcher.is_none() {
                *watcher = Some(start_watcher(host.clone())?);
            }
            if let Some(watcher) = watcher.as_mut() {
                watcher.watch(&dir, notify::RecursiveMode::NonRecursive).map_err(LuaError::external)?;
            }
        }

        *count += 1;
        // From here the 'changed' waits on the world, and whoever waits for work in flight hears it.
        host.wake.notify_one();

        Ok(Watching { host: host.clone(), dir })
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let mut watched = self.host.files.watched.borrow_mut();
        let Some(count) = watched.get_mut(&self.dir) else {
            return;
        };

        *count -= 1;

        if *count == 0 {
            watched.remove(&self.dir);
            if let Some(watcher) = self.host.files.watcher.borrow_mut().as_mut() {
                let _ = watcher.unwatch(&self.dir);
            }
        }
    }
}

pub(crate) async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string()).and_then(|done| done.map_err(|e| e.to_string()))
}

// Waits until the stamp differs from `since`, looking again on every change. The look is under the
// folder's lock, as a write moves the file aside for a moment, and it is armed before the look, so a
// change during it is never missed. A write's own answer goes out before anyone hears of it: while
// one is in flight this waits, and its end wakes it. A path it can't stat keeps waiting.
async fn changed(host: &Rc<Host>, path: String, since: Option<Stamp>) -> Answer {
    let real = match worker(move || disk::resolve(Path::new(&path))).await {
        Ok(real) => real,
        Err(e) => return Answer::Failed(e),
    };
    let _watching = match Watching::new(host, &real) {
        Ok(watching) => watching,
        Err(e) => return Answer::Failed(e.to_string()),
    };

    loop {
        let mut change = std::pin::pin!(host.files.changes.notified());
        change.as_mut().enable();

        let looked = real.clone();
        let now = worker(move || disk::locked(&looked, || disk::stamp(&looked))).await;

        if let Ok(now) = now
            && now != since
            && host.files.writing.get() == 0
        {
            return Answer::Stamp(now);
        }

        change.await;
    }
}

impl ScriptRuntime {
    pub async fn writes_done(&self) {
        while self.host.files.writing.get() > 0 {
            self.woken().await;
        }
    }

    // With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
    pub(crate) fn wait_read(&self, co: LuaThread, path: String, buffer: bool) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let read = worker(move || {
                let real = disk::resolve(Path::new(&path))?;
                let (bytes, stamp) = disk::locked(&real, || disk::read(&real))?;
                let text = if buffer { Some(text_from_utf8(&bytes)?) } else { None };
                Ok((bytes, text, stamp))
            })
            .await;
            let answer = match read {
                Ok((_, Some(text), stamp)) => Answer::Opened(text, stamp),
                Ok((bytes, None, stamp)) => Answer::Read(bytes, stamp),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
        });
    }

    pub(crate) fn wait_walk(&self, co: LuaThread, dir: String, filter: disk::Filter) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = match worker(move || disk::walk(Path::new(&dir), filter)).await {
                Ok(paths) => Answer::Paths(paths),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
        });
    }

    // Never cancelled: stopping halfway is the half-written file this exists to prevent.
    pub(crate) fn wait_write(
        &self,
        co: LuaThread,
        path: String,
        text: Text,
        expected: Option<Stamp>,
        force: bool,
        parents: bool,
    ) {
        let host = self.host.clone();
        host.files.writing.set(host.files.writing.get() + 1);
        tokio::task::spawn_local(async move {
            let written = worker(move || {
                let real = disk::resolve(Path::new(&path))?;
                if parents {
                    disk::make_folder(&real)?;
                }
                disk::locked(&real, || disk::save(&real, &text.chunks(), expected, force))
            })
            .await;
            host.files.writing.set(host.files.writing.get() - 1);
            let answer = match written {
                Ok(stamp) => Answer::Stamp(Some(stamp)),
                Err(e) => Answer::Failed(e),
            };
            // The answer first: its coroutine knows the new stamp before a watcher hears of it.
            host.answer(co, answer);
            host.recheck();
        });
    }

    // Under the folder's lock, so it never answers in the middle of a write.
    pub(crate) fn wait_stat(&self, co: LuaThread, path: String) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let stamp = worker(move || {
                let real = disk::resolve(Path::new(&path))?;
                disk::locked(&real, || disk::stamp(&real))
            })
            .await;
            let answer = match stamp {
                Ok(stamp) => Answer::Stamp(stamp),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
        });
    }

    // The properties that apply to `path` as written, values lowercased as the spec reads them; which
    // one wins over what the file already uses is the config's call.
    pub(crate) fn wait_editorconfig(&self, co: LuaThread, path: String) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = match worker(move || properties(&path)).await {
                Ok(properties) => Answer::Properties(properties),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
        });
    }

    // Answers once the file's stamp differs from `since`, right away if it already does.
    pub(crate) fn wait_changed(&self, co: LuaThread, path: String, since: Option<Stamp>) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = changed(&host, path, since).await;
            host.answer(co, answer);
        });
    }
}

fn properties(path: &str) -> anyhow::Result<Vec<(String, String)>> {
    let mut properties = ec4rs::properties_of(path)?;

    properties.use_fallbacks();

    let mut pairs = Vec::new();

    for (key, value) in &properties {
        pairs.push((key.to_string(), value.to_lowercase().into_str().to_string()));
    }

    Ok(pairs)
}

// notify calls back on a thread of its own; the events cross to this thread through a channel.
fn start_watcher(host: Rc<Host>) -> LuaResult<notify::RecommendedWatcher> {
    let (events, mut rx) = mpsc::unbounded_channel();
    let watcher = notify::recommended_watcher(move |event| {
        // Fails only once the runtime is gone, and then nobody listens.
        let _ = events.send(event);
    })
    .map_err(LuaError::external)?;
    tokio::task::spawn_local(async move {
        while rx.recv().await.is_some() {
            host.recheck();
        }
    });
    Ok(watcher)
}

// The options of `walk` and `grep`, which leave out nothing unless asked.
pub(crate) fn filter_of(request: &LuaTable) -> LuaResult<disk::Filter> {
    Ok(disk::Filter {
        depth: request.get("depth")?,
        ignore: request.get::<Option<bool>>("ignore")?.unwrap_or(false),
        skip_hidden: request.get::<Option<bool>>("skip_hidden")?.unwrap_or(false),
        exclude: request.get::<Option<Vec<String>>>("exclude")?.unwrap_or_default(),
    })
}
