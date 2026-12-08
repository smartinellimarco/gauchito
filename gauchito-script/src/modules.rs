use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use mlua::prelude::*;

#[derive(Default)]
pub(crate) struct Modules {
    dir: RefCell<Option<PathBuf>>,
    loaded: RefCell<HashMap<String, LuaValue>>,
    loading: RefCell<Vec<String>>,
    closed: Cell<bool>,
}

impl Modules {
    pub(crate) fn root(&self, dir: PathBuf) {
        *self.dir.borrow_mut() = Some(dir);
    }

    pub(crate) fn close(&self) {
        self.closed.set(true);
    }

    pub(crate) fn require(&self, lua: &Lua, env: &LuaTable, name: String) -> LuaResult<LuaValue> {
        if self.closed.get() {
            return Err(LuaError::runtime("require: only at the top level of the config"));
        }

        if let Some(value) = self.loaded.borrow().get(&name) {
            return Ok(value.clone());
        }

        if self.loading.borrow().contains(&name) {
            return Err(LuaError::runtime(format!("require: {name} requires itself")));
        }

        let path = self.path(&name)?;
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(e) => return Err(LuaError::runtime(format!("require: {}: {e}", path.display()))),
        };
        let own = lua.create_table()?;

        for pair in env.pairs::<LuaValue, LuaValue>() {
            let (key, value) = pair?;

            own.set(key, value)?;
        }

        self.loading.borrow_mut().push(name.clone());

        let value = lua.load(source).set_name(&name).set_mode(LuaChunkMode::Text).set_environment(own).eval();

        self.loading.borrow_mut().pop();

        let value: LuaValue = value?;

        self.loaded.borrow_mut().insert(name, value.clone());

        Ok(value)
    }

    fn path(&self, name: &str) -> LuaResult<PathBuf> {
        let dir = self.dir.borrow();
        let Some(dir) = dir.as_ref() else {
            return Err(LuaError::runtime("require: the config has no folder"));
        };
        let mut path = dir.clone();

        for part in name.split('.') {
            let plain = part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');

            if part.is_empty() || !plain {
                return Err(LuaError::runtime(format!("require: {name} is not a module name")));
            }

            path.push(part);
        }

        path.set_file_name(format!("{}.lua", name.rsplit('.').next().unwrap_or(name)));

        Ok(path)
    }
}
