mod display;
mod engines;
mod files;
mod frame;
mod host;
mod lua;
mod marks;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::path::Path;
use std::rc::Rc;

use anyhow::Context;
use mlua::prelude::*;
use tokio::sync::{Notify, mpsc};
use tokio::task::AbortHandle;

use gauchito_core::disk::Stamp;

pub use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
pub use frame::{Cursor, CursorShape, Screen};

use files::Files;

// What reaches the input queue from outside Lua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Signal(&'static str),
}

enum Event {
    Input(Input),
    Posted(LuaTable),
    // A background coroutine ended with this error.
    Failure(String),
}

// The one coroutine waiting on 'input'.
struct Reader {
    co: LuaThread,
    only: Option<String>,
    timer: Option<AbortHandle>,
}

// What the host loop and the coroutines it resumes share; `wake` tells the host loop to look again.
#[derive(Default)]
pub(crate) struct Host {
    queue: RefCell<VecDeque<Event>>,
    reader: RefCell<Option<Reader>>,
    // Nothing else can reach the queue from outside once the input channel closes.
    closed: Cell<bool>,
    // What each coroutine waits on, so 'cancel' can stop it. A save stays out: it always finishes.
    tasks: RefCell<HashMap<*const c_void, AbortHandle>>,
    // Empty while the config loads, before the terminal starts.
    screen: RefCell<Option<Box<dyn Screen>>>,
    // Coroutines whose request was answered, waiting for the host loop to resume them with it.
    ready: RefCell<VecDeque<(LuaThread, Answer)>>,
    // The function the config returned; the run is done once it returns.
    main: RefCell<Option<LuaThread>>,
    done: Cell<bool>,
    error: RefCell<Option<String>>,
    files: Files,
    clipboard: RefCell<Option<arboard::Clipboard>>,
    wake: Notify,
}

enum Answer {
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
    Failed(String),
}

pub struct ScriptRuntime {
    lua: Lua,
    // The config's whole world: it runs with this as its _ENV and never sees the globals.
    env: LuaTable,
    host: Rc<Host>,
    // Taken when the config starts: the task that reads it needs the LocalSet.
    input: RefCell<Option<mpsc::UnboundedReceiver<Input>>>,
    // What the config returned; none for a config with nothing to run.
    main: RefCell<Option<LuaFunction>>,
}

impl ScriptRuntime {
    pub fn new(argv: Vec<String>, input: mpsc::UnboundedReceiver<Input>) -> anyhow::Result<Self> {
        let lua = Lua::new();
        let host = Rc::new(Host::default());
        let env = lua::env(&lua, argv, host.clone())?;
        Ok(ScriptRuntime {
            lua,
            env,
            host,
            input: RefCell::new(Some(input)),
            main: RefCell::new(None),
        })
    }

    // Runs the config's top level only, so its errors land before the terminal starts. Its modules
    // come from the folder it is in.
    pub fn load_config(&self, path: &Path) -> anyhow::Result<()> {
        let source = std::fs::read_to_string(path)
            .with_context(|| format!("no config at {}", path.display()))?;
        let root = path.parent().unwrap_or(Path::new("."));
        let require = lua::require(&self.lua, self.env.clone(), root.to_path_buf())?;
        self.env.set("require", require)?;
        self.load(&source)
    }

    fn load(&self, source: &str) -> anyhow::Result<()> {
        let main: Option<LuaFunction> = self
            .lua
            .load(source)
            .set_name("config")
            .set_mode(LuaChunkMode::Text)
            .set_environment(self.env.clone())
            .eval()?;
        *self.main.borrow_mut() = main;
        Ok(())
    }

    // Must run inside a tokio LocalSet: the waits the config asks for are spawned on it. A config
    // that returned no function is done here.
    pub fn start(&self, screen: Box<dyn Screen>) -> anyhow::Result<()> {
        self.lua.set_app_data(lua::Clusters(screen.clusters()));
        *self.host.screen.borrow_mut() = Some(screen);
        self.read_input();
        let Some(main) = self.main.borrow_mut().take() else {
            self.host.done.set(true);
            return Ok(());
        };
        let main = self.lua.create_thread(main)?;
        *self.host.main.borrow_mut() = Some(main.clone());
        self.step(main, Answer::Nothing);
        Ok(())
    }

    fn read_input(&self) {
        let Some(mut input) = self.input.borrow_mut().take() else {
            return;
        };
        let host = self.host.clone();
        tokio::task::spawn_local(async move {
            while let Some(next) = input.recv().await {
                host.queue.borrow_mut().push_back(Event::Input(next));
                host.deliver();
            }
            host.closed.set(true);
            host.deliver();
        });
    }

    // Resumes every answered coroutine, until the config is done or fails.
    pub fn run_ready(&self) {
        while !self.host.done.get() && self.host.error.borrow().is_none() {
            let next = self.host.ready.borrow_mut().pop_front();
            let Some((co, answer)) = next else {
                return;
            };
            self.step(co, answer);
        }
    }

    pub async fn woken(&self) {
        self.host.wake.notified().await
    }

    pub fn error(&self) -> Option<String> {
        self.host.error.borrow_mut().take()
    }

    pub fn done(&self) -> bool {
        self.host.done.get()
    }
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
