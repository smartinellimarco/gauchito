mod api;
mod clipboard;
mod files;
mod host;
mod inbox;
mod objects;
mod ports;
mod requests;
mod scheduler;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use anyhow::Context;
use mlua::prelude::*;
use tokio::sync::mpsc;

use gauchito_ui::{Input, Screen};

use host::Host;
use requests::Answer;

pub(crate) use inbox::{Event, Reader};

pub struct ScriptRuntime {
    lua: Lua,
    env: LuaTable,
    host: Rc<Host>,
    started: LuaTable,
    input: RefCell<Option<mpsc::UnboundedReceiver<Input>>>,
    main: RefCell<Option<LuaFunction>>,
}

impl ScriptRuntime {
    pub fn new(argv: Vec<String>, input: mpsc::UnboundedReceiver<Input>) -> anyhow::Result<Self> {
        let lua = Lua::new();
        let host = Rc::new(Host::default());
        let env = api::env(&lua, argv, host.clone())?;
        let started = lua.create_table()?;
        let weak = lua.create_table()?;

        weak.set("__mode", "k")?;
        started.set_metatable(Some(weak))?;

        Ok(ScriptRuntime { lua, env, host, started, input: RefCell::new(Some(input)), main: RefCell::new(None) })
    }

    pub fn load_config(&self, path: &Path) -> anyhow::Result<()> {
        let source = std::fs::read_to_string(path).with_context(|| format!("no config at {}", path.display()))?;
        let gauchito: LuaTable = self.env.get("gauchito")?;

        gauchito.set("config", std::path::absolute(path)?.to_string_lossy().into_owned())?;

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

    pub fn start(&self, screen: Option<Box<dyn Screen>>) -> anyhow::Result<()> {
        if let Some(screen) = &screen {
            self.lua.set_app_data(api::Clusters(screen.clusters()));
        }

        *self.host.screen.borrow_mut() = screen;
        self.read_input();

        let Some(main) = self.main.borrow_mut().take() else {
            self.host.done.set(true);

            return Ok(());
        };
        let main = self.lua.create_thread(main)?;

        *self.host.main.borrow_mut() = Some(main.clone());
        self.step(main, Answer::nothing());

        Ok(())
    }

    fn read_input(&self) {
        let Some(mut input) = self.input.borrow_mut().take() else {
            return;
        };
        let host = self.host.clone();

        tokio::task::spawn_local(async move {
            while let Some(next) = input.recv().await {
                host.post(Event::Input(next));
            }

            host.inbox.close();
            host.deliver();
        });
    }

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
