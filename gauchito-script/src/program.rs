use std::process::Stdio;

use mlua::prelude::*;
use tokio::process::{Child, Command};

use crate::requests::Request;

pub(crate) struct Program {
    name: String,
    pub(crate) command: Command,
}

impl Program {
    pub(crate) fn of(request: &Request) -> LuaResult<Program> {
        let argv = request.rest()?;
        let cwd: Option<String> = request.field("cwd")?;
        let env: Option<LuaTable> = request.field("env")?;
        let Some((name, args)) = argv.split_first() else {
            return Err(LuaError::runtime(format!("{}: no program to run", request.name())));
        };
        let mut command = Command::new(name);

        command.args(args).stdout(Stdio::piped()).kill_on_drop(true);

        if let Some(cwd) = cwd {
            command.current_dir(cwd);
        }

        if let Some(env) = env {
            for pair in env.pairs::<String, String>() {
                let (name, value) = pair?;

                command.env(name, value);
            }
        }

        Ok(Program { name: name.clone(), command })
    }

    pub(crate) fn start(mut self) -> Result<Child, String> {
        self.command.spawn().map_err(|e| format!("{}: {e}", self.name))
    }
}
