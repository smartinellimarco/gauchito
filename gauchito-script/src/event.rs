use mlua::prelude::*;

use gauchito_ui::Input;

pub(crate) enum Event {
    Input(Input),
    Posted(LuaTable),
    Failure(String),
}

impl Event {
    pub(crate) fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Paste(_)) => Some("paste".into()),
            Event::Input(Input::Signal(_)) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }
}
