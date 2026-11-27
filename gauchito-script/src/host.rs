use std::cell::{RefCell, RefMut};
use std::process::Stdio;
use std::rc::Rc;
use std::time::Duration;

use gauchito_core::Buffer;
use mlua::prelude::*;
use tokio::io::AsyncWriteExt;

use crate::engines::{hits_table, lines_table, spans_table};
use crate::files::filter_of;
use crate::lua::{LuaBuffer, LuaStamp, event_table, stamp_of, stamp_value, text_of};
use crate::{Answer, Event, Host, Input, Reader, Screen, ScriptRuntime};

impl Event {
    fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Signal(_)) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }
}

impl Host {
    // There is none at the top level of the config, and never one when stdout isn't a terminal.
    pub(crate) fn screen(&self, what: &str) -> LuaResult<RefMut<'_, Box<dyn Screen>>> {
        let screen = RefMut::filter_map(self.screen.borrow_mut(), Option::as_mut);

        screen.map_err(|_| LuaError::runtime(format!("{what}: no terminal at the top level, or when stdout isn't one")))
    }

    pub(crate) fn answer(&self, co: LuaThread, answer: Answer) {
        self.tasks.borrow_mut().remove(&co.to_pointer());
        self.ready.borrow_mut().push_back((co, answer));
        self.wake.notify_one();
    }

    // Hands the reader the first event it accepts; the others stay queued, in order.
    pub(crate) fn deliver(&self) {
        let found = {
            let reader = self.reader.borrow();
            let Some(reader) = reader.as_ref() else {
                return;
            };
            let accepted = |event: &Event| match &reader.only {
                Some(only) => event.kind().as_ref() == Some(only),
                None => true,
            };
            self.queue.borrow().iter().position(accepted)
        };
        match found {
            Some(at) => {
                let event = self.queue.borrow_mut().remove(at);
                if let (Some(reader), Some(event)) = (self.take_reader(), event) {
                    self.answer(reader.co, Answer::Event(event));
                }
            }
            None if self.closed.get() => {
                *self.error.borrow_mut() = Some("no input left".into());
                self.wake.notify_one();
            }
            None => {}
        }
    }

    fn take_reader(&self) -> Option<Reader> {
        let reader = self.reader.borrow_mut().take()?;
        if let Some(timer) = &reader.timer {
            timer.abort();
        }
        Some(reader)
    }

    // Spawns what `co` waits on, so a 'cancel' finds it.
    pub(crate) fn work(&self, co: &LuaThread, future: impl Future<Output = ()> + 'static) {
        let task = tokio::task::spawn_local(future);
        self.tasks.borrow_mut().insert(co.to_pointer(), task.abort_handle());
    }

    fn stop_waiting(&self, co: &LuaThread) {
        if let Some(task) = self.tasks.borrow_mut().remove(&co.to_pointer()) {
            task.abort();
        }
        let reading = self.reader.borrow().as_ref().is_some_and(|r| r.co == *co);
        if reading {
            self.take_reader();
        }
        self.stop_watching(co);
    }
}

impl ScriptRuntime {
    pub(crate) fn step(&self, co: LuaThread, answer: Answer) {
        // Closed while its answer waited here.
        if co.status() != LuaThreadStatus::Resumable {
            return;
        }
        let is_main = self.host.main.borrow().as_ref() == Some(&co);
        if let Err(e) = self.try_step(co, answer) {
            if is_main {
                *self.host.error.borrow_mut() = Some(e.to_string());
            } else {
                self.host.queue.borrow_mut().push_back(Event::Failure(e.to_string()));
                self.host.deliver();
            }
        }
    }

    // Runs `co` until it parks on a request or returns; a request to run another coroutine queues
    // it and lets `co` go on.
    fn try_step(&self, co: LuaThread, answer: Answer) -> LuaResult<()> {
        let mut answer = answer;
        loop {
            let args = match answer {
                Answer::Nothing => LuaMultiValue::new(),
                Answer::Event(event) => event_table(&self.lua, event)?.into_lua_multi(&self.lua)?,
                Answer::Read(bytes, stamp) => {
                    (self.lua.create_string(&bytes)?, LuaStamp(stamp)).into_lua_multi(&self.lua)?
                }
                Answer::Opened(text, stamp) => {
                    let buf = LuaBuffer(Rc::new(RefCell::new(Buffer::from_rope(text))));
                    (buf, LuaStamp(stamp)).into_lua_multi(&self.lua)?
                }
                Answer::Stamp(stamp) => stamp_value(&self.lua, stamp)?.into_lua_multi(&self.lua)?,
                Answer::Ran(output) => {
                    let t = self.lua.create_table()?;
                    t.set("code", output.status.code())?;
                    t.set("stdout", self.lua.create_string(&output.stdout)?)?;
                    t.set("stderr", self.lua.create_string(&output.stderr)?)?;
                    t.into_lua_multi(&self.lua)?
                }
                Answer::Paths(paths) => paths.into_lua_multi(&self.lua)?,
                Answer::Spans(spans) => spans_table(&self.lua, spans)?.into_lua_multi(&self.lua)?,
                Answer::Matches(hits, total) => (hits_table(&self.lua, hits)?, total).into_lua_multi(&self.lua)?,
                Answer::Lines(hits) => lines_table(&self.lua, hits)?.into_lua_multi(&self.lua)?,
                Answer::Properties(properties) => {
                    let t = self.lua.create_table()?;
                    for (key, value) in properties {
                        t.set(key, value)?;
                    }
                    t.into_lua_multi(&self.lua)?
                }
                Answer::Failed(e) => (LuaNil, e).into_lua_multi(&self.lua)?,
            };
            let request: LuaValue = co.resume(args)?;

            if co.status() == LuaThreadStatus::Finished {
                if self.host.main.borrow().as_ref() == Some(&co) {
                    self.host.done.set(true);
                }
                return Ok(());
            }

            match request {
                LuaValue::Table(t) => {
                    let flag = |name| t.get::<Option<bool>>(name).map(|v| v.unwrap_or(false));
                    match t.get::<Option<String>>(1)?.as_deref() {
                        Some("input") => self.wait_input(co, t.get("only")?, t.get("timeout")?)?,
                        Some("post") => {
                            self.host.queue.borrow_mut().push_back(Event::Posted(t.get(2)?));
                            self.host.deliver();
                            answer = Answer::Nothing;
                            continue;
                        }
                        Some("cancel") => {
                            self.cancel(&co, t.get(2)?)?;
                            answer = Answer::Nothing;
                            continue;
                        }
                        Some("sleep") => self.wait_sleep(co, t.get(2)?),
                        Some("suspend") => {
                            self.suspend()?;
                            answer = Answer::Nothing;
                            continue;
                        }
                        Some("read") => self.wait_read(co, t.get(2)?, flag("buffer")?),
                        Some("write") => {
                            let force = flag("force")?;
                            let expected = match t.get::<LuaValue>("expected")? {
                                LuaNil if force => None,
                                LuaNil => {
                                    return Err(LuaError::runtime("write: needs expected, or force = true"));
                                }
                                v => stamp_of(v, "write: expected")?,
                            };
                            self.wait_write(
                                co,
                                t.get(2)?,
                                text_of(t.get(3)?, "write")?,
                                expected,
                                force,
                                flag("parents")?,
                            )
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
                    return Ok(());
                }
                LuaValue::Thread(other) => {
                    self.host.ready.borrow_mut().push_back((other, Answer::Nothing));
                    answer = Answer::Nothing;
                }
                other => {
                    return Err(LuaError::runtime(format!("unknown request: {}", other.to_string()?)));
                }
            }
        }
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

    // Stops what `target` waits on and closes it. An answer already queued for it is dropped when
    // its turn comes, and a save goes on: a file is never left half written.
    fn cancel(&self, co: &LuaThread, target: LuaThread) -> LuaResult<()> {
        if *co == target {
            return Err(LuaError::runtime("cancel: a coroutine can't cancel itself"));
        }
        self.host.stop_waiting(&target);
        let library: LuaTable = self.lua.globals().get("coroutine")?;
        let close: LuaFunction = library.get("close")?;
        close.call::<LuaMultiValue>(&target)?;
        if self.host.main.borrow().as_ref() == Some(&target) {
            self.host.done.set(true);
        }
        Ok(())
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
}
