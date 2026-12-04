use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::Mutex;

pub(crate) struct Reading {
    pub(crate) stdout: ChildStdout,
    pub(crate) pending: Vec<u8>,
}

pub(crate) struct Process {
    pub(crate) child: RefCell<Child>,
    pub(crate) stdin: Arc<Mutex<Option<ChildStdin>>>,
    pub(crate) reading: Arc<Mutex<Reading>>,
}

pub(crate) struct LuaProcess(pub(crate) Rc<Process>);

impl LuaProcess {
    pub(crate) fn new(mut child: Child) -> Self {
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("spawned with a piped stdout");
        let reading = Reading { stdout, pending: Vec::new() };

        LuaProcess(Rc::new(Process {
            child: RefCell::new(child),
            stdin: Arc::new(Mutex::new(stdin)),
            reading: Arc::new(Mutex::new(reading)),
        }))
    }
}

impl LuaUserData for LuaProcess {}
