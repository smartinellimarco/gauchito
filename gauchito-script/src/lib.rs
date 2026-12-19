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

pub(crate) use inbox::{Event, Reader};

pub struct ScriptRuntime {
    lua: Lua,
    env: LuaTable,
    host: Rc<Host>,
    input: RefCell<Option<mpsc::UnboundedReceiver<Input>>>,
    main: RefCell<Option<LuaFunction>>,
}

impl ScriptRuntime {
    pub fn new(argv: Vec<String>, input: mpsc::UnboundedReceiver<Input>) -> anyhow::Result<Self> {
        let lua = Lua::new();
        let host = Rc::new(Host::new(&lua)?);
        let env = api::env(&lua, argv, host.clone())?;

        Ok(ScriptRuntime { lua, env, host, input: RefCell::new(Some(input)), main: RefCell::new(None) })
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

    fn start(&self, screen: Option<Box<dyn Screen>>) -> anyhow::Result<()> {
        if let Some(screen) = &screen {
            self.lua.set_app_data(api::Clusters(screen.clusters()));
        }

        *self.host.screen.borrow_mut() = screen;
        self.read_input();

        match self.main.borrow_mut().take() {
            Some(main) => self.start_main(main)?,
            None => self.host.scheduler.decide(Ok(())),
        }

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
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
