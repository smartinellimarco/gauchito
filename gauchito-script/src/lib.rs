mod api;
mod clipboard;
mod event;
mod files;
mod host;
mod mailbox;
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

pub(crate) use event::Event;

pub struct ScriptRuntime {
    lua: Lua,
    env: LuaTable,
    host: Rc<Host>,
    input: RefCell<Option<mpsc::UnboundedReceiver<Input>>>,
    config: RefCell<Option<LuaFunction>>,
}

// The main coroutine runs the config from its first line, and then the function it returns.
const MAIN: &str = "
local config = ...

return function()
    local editor = config()

    if editor then editor() end
end
";

impl ScriptRuntime {
    pub fn new(argv: Vec<String>, input: mpsc::UnboundedReceiver<Input>) -> anyhow::Result<Self> {
        let lua = Lua::new();
        let host = Rc::new(Host::new(&lua)?);
        let env = api::env(&lua, argv, host.clone())?;

        Ok(ScriptRuntime { lua, env, host, input: RefCell::new(Some(input)), config: RefCell::new(None) })
    }

    pub fn load_config(&self, path: &Path) -> anyhow::Result<()> {
        let source = std::fs::read_to_string(path).with_context(|| format!("no config at {}", path.display()))?;
        let gauchito: LuaTable = self.env.get("gauchito")?;

        gauchito.set("config", std::path::absolute(path)?.to_string_lossy().into_owned())?;

        self.load(&source)
    }

    fn load(&self, source: &str) -> anyhow::Result<()> {
        let config = self
            .lua
            .load(source)
            .set_name("config")
            .set_mode(LuaChunkMode::Text)
            .set_environment(self.env.clone())
            .into_function()?;

        *self.config.borrow_mut() = Some(config);

        Ok(())
    }

    fn start(&self, screen: Option<Box<dyn Screen>>) -> anyhow::Result<()> {
        if let Some(screen) = &screen {
            self.lua.set_app_data(api::Clusters(screen.clusters()));
        }

        *self.host.screen.borrow_mut() = screen;
        self.read_input();

        let config = self.config.borrow_mut().take().context("no config was loaded")?;
        let main = self.lua.load(MAIN).set_name("=gau").call(config)?;

        self.start_main(main)?;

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
        });
    }
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
