use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mlua::prelude::*;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc};

use gauchito_core::disk::{self, Stamp};
use gauchito_core::{Buffer, fuzzy, search, text_from_utf8};
use gauchito_ui::{Input, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use crate::buffer::{LuaBuffer, Text, boundary, text_of};
use crate::env::LuaMatcher;
use crate::{Event, Host, Reader, ScriptRuntime};

// What a request answers, before it crosses into Lua.
pub(crate) enum Answer {
    Nothing,
    Event(Event),
    Read(Vec<u8>, Stamp),
    Opened(ropey::Rope, Stamp),
    // None: the file isn't there.
    Stamp(Option<Stamp>),
    Ran(std::process::Output),
    Paths(Vec<String>),
    Spans(Vec<(usize, usize)>),
    Matches(Vec<gauchito_core::fuzzy::Hit>, usize),
    Lines(Vec<gauchito_core::disk::Hit>),
    Properties(Vec<(String, String)>),
    Failed(String),
}

impl ScriptRuntime {
    // The catalog of what touches the world, in the order `gauchito.lua` lists it. None: `co` parks
    // until its answer comes; an answer: it goes on at once. A coroutine yielded runs in the background.
    pub(crate) fn ask(&self, co: LuaThread, request: LuaValue) -> LuaResult<Option<Answer>> {
        let t = match request {
            LuaValue::Table(t) => t,
            LuaValue::Thread(other) => {
                self.host.ready.borrow_mut().push_back((other, Answer::Nothing));
                return Ok(Some(Answer::Nothing));
            }
            other => return Err(LuaError::runtime(format!("unknown request: {}", other.to_string()?))),
        };
        let flag = |name| t.get::<Option<bool>>(name).map(|v| v.unwrap_or(false));

        match t.get::<Option<String>>(1)?.as_deref() {
            Some("input") => self.wait_input(co, t.get("only")?, t.get("timeout")?)?,
            Some("post") => {
                self.host.queue.borrow_mut().push_back(Event::Posted(t.get(2)?));
                self.host.deliver();
                return Ok(Some(Answer::Nothing));
            }
            Some("cancel") => {
                self.cancel(&co, t.get(2)?)?;
                return Ok(Some(Answer::Nothing));
            }
            Some("suspend") => {
                self.suspend()?;
                return Ok(Some(Answer::Nothing));
            }
            Some("sleep") => self.wait_sleep(co, t.get(2)?),
            Some("read") => self.wait_read(co, t.get(2)?, flag("buffer")?),
            Some("write") => {
                let force = flag("force")?;
                let expected = match t.get::<LuaValue>("expected")? {
                    LuaNil if force => None,
                    LuaNil => return Err(LuaError::runtime("write: needs expected, or force = true")),
                    v => stamp_of(v, "write: expected")?,
                };
                self.wait_write(co, t.get(2)?, text_of(t.get(3)?, "write")?, expected, force, flag("parents")?)
            }
            Some("stat") => self.wait_stat(co, t.get(2)?),
            Some("editorconfig") => self.wait_editorconfig(co, t.get(2)?),
            Some("changed") => {
                let since = stamp_of(t.get("since")?, "changed: since")?;
                self.wait_changed(co, t.get(2)?, since)
            }
            Some("run") => self.wait_run(co, &t)?,
            Some("walk") => self.wait_walk(co, t.get(2)?, filter_of(&t)?),
            Some("search") => self.wait_search(co, &t)?,
            Some("match") => self.wait_match(co, &t)?,
            Some("grep") => self.wait_grep(co, t.get(2)?, t.get(3)?, filter_of(&t)?, flag("skip_binary")?),
            other => {
                return Err(LuaError::runtime(format!(
                    "unknown request: {}",
                    other.unwrap_or("a table without a name")
                )));
            }
        }

        Ok(None)
    }

    fn wait_input(&self, co: LuaThread, only: Option<String>, timeout: Option<u64>) -> LuaResult<()> {
        if self.host.reader.borrow().is_some() {
            return Err(LuaError::runtime("input: another coroutine is reading"));
        }
        let timer = timeout.map(|ms| {
            let host = self.host.clone();
            let timer = tokio::task::spawn_local(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                if let Some(reader) = host.take_reader() {
                    host.answer(reader.co, Answer::Nothing);
                }
            });
            timer.abort_handle()
        });
        *self.host.reader.borrow_mut() = Some(Reader { co, only, timer });
        self.host.deliver();
        Ok(())
    }

    // Nothing else runs while the process is stopped, so this answers in place.
    fn suspend(&self) -> LuaResult<()> {
        self.host.screen("suspend")?.suspend().map_err(LuaError::external)
    }

    fn wait_sleep(&self, co: LuaThread, ms: u64) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            host.answer(co, Answer::Nothing);
        });
    }

    // With `buffer`, the text comes back as a buffer made on the worker, and never crosses into Lua.
    fn wait_read(&self, co: LuaThread, path: String, buffer: bool) {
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

    // Never cancelled: stopping halfway is the half-written file this exists to prevent.
    fn wait_write(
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
    fn wait_stat(&self, co: LuaThread, path: String) {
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
    fn wait_editorconfig(&self, co: LuaThread, path: String) {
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
    fn wait_changed(&self, co: LuaThread, path: String, since: Option<Stamp>) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = changed(&host, path, since).await;
            host.answer(co, answer);
        });
    }

    // The program and its arguments go as they are, no shell in between. A program that exits with
    // an error still answers, with its code; only one that can't start fails.
    fn wait_run(&self, co: LuaThread, request: &LuaTable) -> LuaResult<()> {
        let argv: Vec<String> = request.sequence_values().skip(1).collect::<LuaResult<_>>()?;
        let input = match request.get::<LuaValue>("input")? {
            LuaNil => None,
            value => Some(text_of(value, "run: input")?),
        };
        let cwd: Option<String> = request.get("cwd")?;
        let Some((program, args)) = argv.split_first() else {
            return Err(LuaError::runtime("run: no program to run"));
        };

        let mut command = tokio::process::Command::new(program);
        command
            .args(args)
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Nothing the config started outlives gau.
            .kill_on_drop(true);
        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                self.host.answer(co, Answer::Failed(format!("{program}: {e}")));
                return Ok(());
            }
        };

        let host = self.host.clone();
        let stdin = child.stdin.take();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            // Written while the output is read, so a program that writes before it has read all of
            // its input can't stall on full pipes.
            let feed = async move {
                if let (Some(mut stdin), Some(input)) = (stdin, input) {
                    for chunk in input.chunks() {
                        if stdin.write_all(chunk).await.is_err() {
                            break;
                        }
                    }
                }
            };
            let (_, output) = tokio::join!(feed, child.wait_with_output());
            let answer = match output {
                Ok(output) => Answer::Ran(output),
                Err(e) => Answer::Failed(e.to_string()),
            };
            host.answer(co, answer);
        });
        Ok(())
    }

    fn wait_walk(&self, co: LuaThread, dir: String, filter: disk::Filter) {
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

    // The worker gets a clone of the rope, which costs a pointer, so typing goes on meanwhile.
    fn wait_search(&self, co: LuaThread, request: &LuaTable) -> LuaResult<()> {
        let buf: LuaUserDataRef<LuaBuffer> = request.get(2)?;
        let pattern: String = request.get(3)?;
        let (from, to): (Option<usize>, Option<usize>) = (request.get(4)?, request.get(5)?);
        let (rope, from, to) = {
            let buf = buf.0.borrow();
            let len = buf.text().len();
            let to = boundary(&buf, to.unwrap_or(len).min(len))?;
            let from = boundary(&buf, from.unwrap_or(0).min(to))?;
            (buf.text().clone(), from, to)
        };
        self.answer_later(co, async move {
            match cancellable(move |c| search::search(&rope, &pattern, from, to, c)).await {
                Ok(spans) => Answer::Spans(spans),
                Err(e) => Answer::Failed(e),
            }
        });
        Ok(())
    }

    fn wait_match(&self, co: LuaThread, request: &LuaTable) -> LuaResult<()> {
        let matcher: LuaUserDataRef<LuaMatcher> = request.get(2)?;
        let query: String = request.get(3)?;
        let n: usize = request.get(4)?;
        let (items, paths) = (matcher.items.clone(), matcher.paths);
        self.answer_later(co, async move {
            let best = cancellable(move |c| Ok(fuzzy::best(&items, paths, &query, n, c))).await;
            match best {
                Ok((hits, total)) => Answer::Matches(hits, total),
                Err(e) => Answer::Failed(e),
            }
        });
        Ok(())
    }

    fn wait_grep(
        &self,
        co: LuaThread,
        dir: String,
        pattern: String,
        filter: disk::Filter,
        skip_binary: bool,
    ) {
        self.answer_later(co, async move {
            let grep = move |c: &AtomicBool| disk::grep(Path::new(&dir), &pattern, filter, skip_binary, c);
            match cancellable(grep).await {
                Ok(hits) => Answer::Lines(hits),
                Err(e) => Answer::Failed(e),
            }
        });
    }

    fn answer_later(&self, co: LuaThread, answer: impl Future<Output = Answer> + 'static) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = answer.await;
            host.answer(co, answer);
        });
    }

    pub async fn writes_done(&self) {
        while self.host.files.writing.get() > 0 {
            self.woken().await;
        }
    }
}

impl Answer {
    pub(crate) fn into_lua(self, lua: &Lua) -> LuaResult<LuaMultiValue> {
        Ok(match self {
            Answer::Nothing => LuaMultiValue::new(),
            Answer::Event(event) => event_table(lua, event)?.into_lua_multi(lua)?,
            Answer::Read(bytes, stamp) => (lua.create_string(&bytes)?, LuaStamp(stamp)).into_lua_multi(lua)?,
            Answer::Opened(text, stamp) => {
                let buf = LuaBuffer(Rc::new(RefCell::new(Buffer::from_rope(text))));
                (buf, LuaStamp(stamp)).into_lua_multi(lua)?
            }
            Answer::Stamp(stamp) => stamp_value(lua, stamp)?.into_lua_multi(lua)?,
            Answer::Ran(output) => {
                let t = lua.create_table()?;
                t.set("code", output.status.code())?;
                t.set("stdout", lua.create_string(&output.stdout)?)?;
                t.set("stderr", lua.create_string(&output.stderr)?)?;
                t.into_lua_multi(lua)?
            }
            Answer::Paths(paths) => paths.into_lua_multi(lua)?,
            Answer::Spans(spans) => spans_table(lua, spans)?.into_lua_multi(lua)?,
            Answer::Matches(hits, total) => (hits_table(lua, hits)?, total).into_lua_multi(lua)?,
            Answer::Lines(hits) => lines_table(lua, hits)?.into_lua_multi(lua)?,
            Answer::Properties(properties) => {
                let t = lua.create_table()?;
                for (key, value) in properties {
                    t.set(key, value)?;
                }
                t.into_lua_multi(lua)?
            }
            Answer::Failed(e) => (LuaNil, e).into_lua_multi(lua)?,
        })
    }
}

fn event_table(lua: &Lua, event: Event) -> LuaResult<LuaTable> {
    match event {
        Event::Input(Input::Key(key)) => key_table(lua, key),
        Event::Input(Input::Mouse(mouse)) => mouse_table(lua, mouse),
        Event::Input(Input::Resize(w, h)) => {
            let t = lua.create_table()?;

            t.set("kind", "resize")?;
            t.set("w", w)?;
            t.set("h", h)?;

            Ok(t)
        }
        Event::Input(Input::Signal(name)) => {
            let t = lua.create_table()?;

            t.set("kind", "signal")?;
            t.set("name", name)?;

            Ok(t)
        }
        Event::Posted(table) => Ok(table),
        Event::Failure(message) => {
            let t = lua.create_table()?;

            t.set("kind", "error")?;
            t.set("message", message)?;

            Ok(t)
        }
    }
}

fn mouse_table(lua: &Lua, event: MouseEvent) -> LuaResult<LuaTable> {
    let button = |b: MouseButton| match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
    };
    let (action, button, direction) = match event.kind {
        MouseEventKind::Down(b) => ("press", Some(button(b)), None),
        MouseEventKind::Up(b) => ("release", Some(button(b)), None),
        MouseEventKind::Drag(b) => ("drag", Some(button(b)), None),
        MouseEventKind::Moved => ("move", None, None),
        MouseEventKind::ScrollUp => ("scroll", None, Some("up")),
        MouseEventKind::ScrollDown => ("scroll", None, Some("down")),
        MouseEventKind::ScrollLeft => ("scroll", None, Some("left")),
        MouseEventKind::ScrollRight => ("scroll", None, Some("right")),
    };
    let t = lua.create_table()?;

    t.set("kind", "mouse")?;
    t.set("action", action)?;
    t.set("button", button)?;
    t.set("direction", direction)?;
    t.set("x", event.column)?;
    t.set("y", event.row)?;
    t.set("shift", event.modifiers.contains(KeyModifiers::SHIFT))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;

    Ok(t)
}

fn key_table(lua: &Lua, event: KeyEvent) -> LuaResult<LuaTable> {
    let (code, ch): (String, Option<char>) = match event.code {
        KeyCode::Char(' ') => ("space".into(), Some(' ')),
        KeyCode::Char(c) => ("char".into(), Some(c)),
        KeyCode::Enter => ("enter".into(), None),
        KeyCode::Esc => ("esc".into(), None),
        KeyCode::Backspace => ("backspace".into(), None),
        KeyCode::Delete => ("del".into(), None),
        KeyCode::Insert => ("ins".into(), None),
        KeyCode::Tab | KeyCode::BackTab => ("tab".into(), None),
        KeyCode::Left => ("left".into(), None),
        KeyCode::Right => ("right".into(), None),
        KeyCode::Up => ("up".into(), None),
        KeyCode::Down => ("down".into(), None),
        KeyCode::Home => ("home".into(), None),
        KeyCode::End => ("end".into(), None),
        KeyCode::PageUp => ("pageup".into(), None),
        KeyCode::PageDown => ("pagedown".into(), None),
        KeyCode::F(n) => (format!("f{n}"), None),
        _ => ("unknown".into(), None),
    };

    let t = lua.create_table()?;

    t.set("kind", "key")?;
    t.set("code", code)?;
    t.set("ch", ch.map(String::from))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;
    t.set("shift", event.modifiers.contains(KeyModifiers::SHIFT) || event.code == KeyCode::BackTab)?;

    Ok(t)
}

fn hits_table(lua: &Lua, hits: Vec<fuzzy::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for hit in hits {
        let t = lua.create_table()?;
        t.set("index", hit.index + 1)?;
        t.set("positions", hit.positions)?;
        list.push(t)?;
    }
    Ok(list)
}

fn lines_table(lua: &Lua, hits: Vec<disk::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for hit in hits {
        let t = lua.create_table()?;
        t.set("path", hit.path)?;
        t.set("line", hit.line)?;
        t.set("column", hit.column)?;
        t.set("text", hit.text)?;
        list.push(t)?;
    }
    Ok(list)
}

fn spans_table(lua: &Lua, spans: Vec<(usize, usize)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for (from, to) in spans {
        let t = lua.create_table()?;
        t.set("from", from)?;
        t.set("to", to)?;
        list.push(t)?;
    }
    Ok(list)
}

// Opaque like the version: Lua compares it and nothing else. A file that isn't there is false.
pub(crate) struct LuaStamp(pub(crate) Stamp);

impl LuaUserData for LuaStamp {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaStamp>| Ok(this.0 == other.0));
    }
}

fn stamp_value(lua: &Lua, stamp: Option<Stamp>) -> LuaResult<LuaValue> {
    match stamp {
        Some(stamp) => LuaStamp(stamp).into_lua(lua),
        None => Ok(LuaValue::Boolean(false)),
    }
}

pub(crate) fn stamp_of(value: LuaValue, what: &str) -> LuaResult<Option<Stamp>> {
    match value {
        LuaValue::Boolean(false) => Ok(None),
        LuaValue::UserData(ud) if ud.is::<LuaStamp>() => Ok(Some(ud.borrow::<LuaStamp>()?.0)),
        _ => Err(LuaError::runtime(format!("{what} must be a stamp or false"))),
    }
}

#[derive(Default)]
pub(crate) struct Files {
    pub(crate) writing: Cell<usize>,
    // Wakes every 'changed' to look again: a watcher event, or the end of a write.
    changes: Notify,
    pub(crate) watcher: RefCell<Option<disk::Watcher>>,
}

impl Host {
    fn recheck(&self) {
        self.files.changes.notify_waiters();
    }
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

// The file's folder is watched while this lives, so a 'cancel' that drops the wait stops it too.
struct Watching {
    host: Rc<Host>,
    dir: PathBuf,
}

impl Watching {
    fn new(host: &Rc<Host>, path: &Path) -> LuaResult<Watching> {
        let dir = path.parent().unwrap_or(path).to_path_buf();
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
            host.recheck();
        }
    });
    Ok(watcher)
}

async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string()).and_then(|done| done.map_err(|e| e.to_string()))
}

// Set when the coroutine that waits is cancelled, which drops the future holding this.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

async fn cancellable<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let flag = Arc::new(AtomicBool::new(false));
    let _cancel = CancelOnDrop(flag.clone());
    worker(move || work(&flag)).await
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

// The options of `walk` and `grep`, which leave out nothing unless asked.
fn filter_of(request: &LuaTable) -> LuaResult<disk::Filter> {
    Ok(disk::Filter {
        depth: request.get("depth")?,
        ignore: request.get::<Option<bool>>("ignore")?.unwrap_or(false),
        skip_hidden: request.get::<Option<bool>>("skip_hidden")?.unwrap_or(false),
        exclude: request.get::<Option<Vec<String>>>("exclude")?.unwrap_or_default(),
    })
}
