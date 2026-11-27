use std::time::Duration;

use mlua::prelude::*;

use gauchito_ui::{Input, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::{Answer, nothing};
use crate::{Event, Host, Reader, ScriptRuntime};

// The next event, of kind `only` when given; nothing once `timeout` ms pass first.
pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let only: Option<String> = request.get("only")?;
    let timeout: Option<u64> = request.get("timeout")?;

    if rt.host.reader.borrow().is_some() {
        return Err(LuaError::runtime("input: another coroutine is reading"));
    }

    let timer = timeout.map(|ms| {
        let host = rt.host.clone();
        let timer = tokio::task::spawn_local(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            if let Some(reader) = host.take_reader() {
                host.answer(reader.co, nothing());
            }
        });
        timer.abort_handle()
    });

    *rt.host.reader.borrow_mut() = Some(Reader { co, only, timer });
    rt.host.deliver();

    Ok(None)
}

impl Host {
    // Hands the reader the first event it accepts; the others stay queued, in order.
    pub(crate) fn deliver(&self) {
        let found = {
            let reader = self.reader.borrow();
            let Some(reader) = reader.as_ref() else {
                return;
            };
            let accepted = |event: &Event| match &reader.only {
                Some(only) => event.kind().as_ref() == Some(only),
                None => true,
            };
            self.queue.borrow().iter().position(accepted)
        };
        match found {
            Some(at) => {
                let event = self.queue.borrow_mut().remove(at);
                if let (Some(reader), Some(event)) = (self.take_reader(), event) {
                    self.answer(reader.co, Box::new(move |lua| event_table(lua, event)?.into_lua_multi(lua)));
                }
            }
            None if self.closed.get() => {
                *self.error.borrow_mut() = Some("no input left".into());
                self.wake.notify_one();
            }
            None => {}
        }
    }

    pub(crate) fn take_reader(&self) -> Option<Reader> {
        let reader = self.reader.borrow_mut().take()?;
        if let Some(timer) = &reader.timer {
            timer.abort();
        }
        Some(reader)
    }
}

impl Event {
    fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Signal(_)) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }
}

fn event_table(lua: &Lua, event: Event) -> LuaResult<LuaTable> {
    match event {
        Event::Input(Input::Key(key)) => key_table(lua, key),
        Event::Input(Input::Mouse(mouse)) => mouse_table(lua, mouse),
        Event::Input(Input::Resize(w, h)) => {
            let t = lua.create_table()?;

            t.set("kind", "resize")?;
            t.set("w", w)?;
            t.set("h", h)?;

            Ok(t)
        }
        Event::Input(Input::Signal(name)) => {
            let t = lua.create_table()?;

            t.set("kind", "signal")?;
            t.set("name", name)?;

            Ok(t)
        }
        Event::Posted(table) => Ok(table),
        Event::Failure(message) => {
            let t = lua.create_table()?;

            t.set("kind", "error")?;
            t.set("message", message)?;

            Ok(t)
        }
    }
}

fn mouse_table(lua: &Lua, event: MouseEvent) -> LuaResult<LuaTable> {
    let button = |b: MouseButton| match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
    };
    let (action, button, direction) = match event.kind {
        MouseEventKind::Down(b) => ("press", Some(button(b)), None),
        MouseEventKind::Up(b) => ("release", Some(button(b)), None),
        MouseEventKind::Drag(b) => ("drag", Some(button(b)), None),
        MouseEventKind::Moved => ("move", None, None),
        MouseEventKind::ScrollUp => ("scroll", None, Some("up")),
        MouseEventKind::ScrollDown => ("scroll", None, Some("down")),
        MouseEventKind::ScrollLeft => ("scroll", None, Some("left")),
        MouseEventKind::ScrollRight => ("scroll", None, Some("right")),
    };
    let t = lua.create_table()?;

    t.set("kind", "mouse")?;
    t.set("action", action)?;
    t.set("button", button)?;
    t.set("direction", direction)?;
    t.set("x", event.column)?;
    t.set("y", event.row)?;
    t.set("shift", event.modifiers.contains(KeyModifiers::SHIFT))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;

    Ok(t)
}

fn key_table(lua: &Lua, event: KeyEvent) -> LuaResult<LuaTable> {
    let (code, ch): (String, Option<char>) = match event.code {
        KeyCode::Char(' ') => ("space".into(), Some(' ')),
        KeyCode::Char(c) => ("char".into(), Some(c)),
        KeyCode::Enter => ("enter".into(), None),
        KeyCode::Esc => ("esc".into(), None),
        KeyCode::Backspace => ("backspace".into(), None),
        KeyCode::Delete => ("del".into(), None),
        KeyCode::Insert => ("ins".into(), None),
        KeyCode::Tab | KeyCode::BackTab => ("tab".into(), None),
        KeyCode::Left => ("left".into(), None),
        KeyCode::Right => ("right".into(), None),
        KeyCode::Up => ("up".into(), None),
        KeyCode::Down => ("down".into(), None),
        KeyCode::Home => ("home".into(), None),
        KeyCode::End => ("end".into(), None),
        KeyCode::PageUp => ("pageup".into(), None),
        KeyCode::PageDown => ("pagedown".into(), None),
        KeyCode::F(n) => (format!("f{n}"), None),
        _ => ("unknown".into(), None),
    };

    let t = lua.create_table()?;

    t.set("kind", "key")?;
    t.set("code", code)?;
    t.set("ch", ch.map(String::from))?;
    t.set("ctrl", event.modifiers.contains(KeyModifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(KeyModifiers::ALT))?;
    t.set("shift", event.modifiers.contains(KeyModifiers::SHIFT) || event.code == KeyCode::BackTab)?;

    Ok(t)
}
