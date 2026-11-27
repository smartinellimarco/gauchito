use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::prelude::*;
use notify::Watcher;
use tokio::sync::{Mutex, mpsc};

use gauchito_core::disk::{self, Stamp};
use gauchito_core::text_from_utf8;

use crate::lua::Text;
use crate::{Answer, Host, ScriptRuntime};

#[derive(Default)]
pub(crate) struct Files {
    pub(crate) writing: Cell<usize>,
    // Who waits on 'changed', for which real path, and the stamp it already knows.
    changing: RefCell<Vec<(LuaThread, PathBuf, Option<Stamp>)>>,
    watched: RefCell<HashMap<PathBuf, usize>>,
    turns: RefCell<HashMap<PathBuf, Rc<Mutex<()>>>>,
    watcher: RefCell<Option<notify::RecommendedWatcher>>,
}

impl Host {
    // A path whose turn is held is in the middle of a read or a write, and a write moves the file
    // aside for a moment; whoever holds the turn rechecks when it lets go.
    fn recheck(&self) {
        let waiting = std::mem::take(&mut *self.files.changing.borrow_mut());
        for (co, path, since) in waiting {
            let now = match self.turn(&path).try_lock() {
                Ok(_turn) => disk::stamp(&path).ok(),
                Err(_) => None,
            };
            match now {
                Some(now) if now != since => {
                    self.unwatch(&path);
                    self.answer(co, Answer::Stamp(now));
                }
                _ => self.files.changing.borrow_mut().push((co, path, since)),
            }
        }
    }

    fn turn(&self, path: &Path) -> Rc<Mutex<()>> {
        self.files.turns.borrow_mut().entry(path.to_path_buf()).or_default().clone()
    }

    pub(crate) fn stop_watching(&self, co: &LuaThread) {
        let mut changing = self.files.changing.borrow_mut();
        if let Some(at) = changing.iter().position(|(waiting, ..)| waiting == co) {
            let (_, path, _) = changing.swap_remove(at);
            drop(changing);
            self.unwatch(&path);
        }
    }

    fn unwatch(&self, path: &Path) {
        let dir = path.parent().unwrap_or(path);
        let mut watched = self.files.watched.borrow_mut();
        let Some(count) = watched.get_mut(dir) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            watched.remove(dir);
            if let Some(watcher) = self.files.watcher.borrow_mut().as_mut() {
                let _ = watcher.unwatch(dir);
            }
        }
    }
}

pub(crate) async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string()).and_then(|done| done.map_err(|e| e.to_string()))
}

impl ScriptRuntime {
    // The watcher reports real paths, and a symlink and its target must wait in the same line.
    // Resolved when asked, so requests reach the file's turn in the order they were made.
    fn real(&self, co: &LuaThread, path: &str) -> Option<PathBuf> {
        match disk::resolve(Path::new(path)) {
            Ok(real) => Some(real),
            Err(e) => {
                self.host.answer(co.clone(), Answer::Failed(e.to_string()));
                None
            }
        }
    }

    pub async fn writes_done(&self) {
        while self.host.files.writing.get() > 0 {
            self.woken().await;
        }
    }

    // With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
    pub(crate) fn wait_read(&self, co: LuaThread, path: String, buffer: bool) {
        let Some(real) = self.real(&co, &path) else {
            return;
        };
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let read = {
                let turn = host.turn(&real);
                let _turn = turn.lock().await;
                worker(move || {
                    let (bytes, stamp) = disk::locked(&real, || disk::read(&real))?;
                    let text = if buffer { Some(text_from_utf8(&bytes)?) } else { None };
                    Ok((bytes, text, stamp))
                })
                .await
            };
            let answer = match read {
                Ok((_, Some(text), stamp)) => Answer::Opened(text, stamp),
                Ok((bytes, None, stamp)) => Answer::Read(bytes, stamp),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
            host.recheck();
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
        let Some(real) = self.real(&co, &path) else {
            return;
        };
        let host = self.host.clone();
        host.files.writing.set(host.files.writing.get() + 1);
        tokio::task::spawn_local(async move {
            let written = {
                let turn = host.turn(&real);
                let _turn = turn.lock().await;
                worker(move || {
                    if parents {
                        disk::make_folder(&real)?;
                    }
                    disk::locked(&real, || disk::save(&real, &text.chunks(), expected, force))
                })
                .await
            };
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

    // Waits only for a read or a write already on the file's turn, so it never answers mid-write.
    pub(crate) fn wait_stat(&self, co: LuaThread, path: String) {
        let Some(real) = self.real(&co, &path) else {
            return;
        };
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let stamp = {
                let turn = host.turn(&real);
                let _turn = turn.lock().await;
                worker(move || disk::stamp(&real)).await
            };
            let answer = match stamp {
                Ok(stamp) => Answer::Stamp(stamp),
                Err(e) => Answer::Failed(e),
            };
            host.answer(co, answer);
            host.recheck();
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
        let Some(real) = self.real(&co, &path) else {
            return;
        };
        if let Err(e) = watch(&self.host, &real) {
            return self.host.answer(co, Answer::Failed(e.to_string()));
        }
        self.host.files.changing.borrow_mut().push((co, real, since));
        self.host.recheck();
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

fn watch(host: &Rc<Host>, path: &Path) -> LuaResult<()> {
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
    Ok(())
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
