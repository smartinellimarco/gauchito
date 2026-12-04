use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use mlua::prelude::*;

#[derive(Default)]
pub(crate) struct Channel {
    pub(crate) values: VecDeque<LuaValue>,
    pub(crate) reader: Option<LuaThread>,
    pub(crate) closed: bool,
}

#[derive(Clone, Default)]
pub(crate) struct LuaChannel(pub(crate) Rc<RefCell<Channel>>);

impl Channel {
    pub(crate) fn busy(&self) -> bool {
        match &self.reader {
            Some(reader) => reader.status() == LuaThreadStatus::Resumable,
            None => false,
        }
    }

    pub(crate) fn waiting(&mut self) -> Option<LuaThread> {
        let reader = self.reader.take()?;

        if reader.status() != LuaThreadStatus::Resumable {
            return None;
        }

        Some(reader)
    }
}

impl LuaUserData for LuaChannel {}
