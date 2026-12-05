use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedReceiver;

use gauchito_core::disk::{Change, TreeWatcher};

pub(crate) struct LuaWatch {
    pub(crate) watcher: RefCell<Option<TreeWatcher>>,
    pub(crate) changes: Arc<Mutex<UnboundedReceiver<(PathBuf, Change)>>>,
}

impl LuaUserData for LuaWatch {}
