use std::time::Duration;

use mlua::prelude::*;

use gauchito_ui::{Input, KeyCode, KeyEvent, Modifiers, MouseButton, MouseEvent, MouseEventKind};

use super::Request;
use crate::{Answer, Event, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let only: Option<String> = request.field("only")?;
    let timeout: Option<u64> = request.field("timeout")?;

    request.finish()?;

    if rt.host.inbox.has_reader() {
        return Err(LuaError::runtime("input: another coroutine is reading"));
    }

    let from_terminal = matches!(only.as_deref(), None | Some("key" | "mouse" | "resize" | "paste"));

    if from_terminal && let Some(screen) = rt.host.screen.borrow_mut().as_mut() {
        screen.take().map_err(LuaError::external)?;
    }

    let event = rt.host.inbox.recv(move |event| match &only {
        Some(only) => event.kind().as_deref() == Some(only.as_str()),
        None => true,
    });

    rt.host.scheduler.wait(co, async move {
        let event = match timeout {
            Some(ms) => tokio::time::timeout(Duration::from_millis(ms), event).await.ok(),
            None => Some(event.await),
        };

        match event {
            Some(Ok(event)) => Answer::table(move |lua| event_table(lua, event.open())),
            _ => Answer::nothing(),
        }
    });

    Ok(None)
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
        Event::Input(Input::Paste(text)) => {
            let t = lua.create_table()?;

            t.set("kind", "paste")?;
            t.set("text", text)?;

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
    t.set("shift", event.modifiers.contains(Modifiers::SHIFT))?;
    t.set("ctrl", event.modifiers.contains(Modifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(Modifiers::ALT))?;

    Ok(t)
}

fn key_table(lua: &Lua, event: KeyEvent) -> LuaResult<LuaTable> {
    let (code, ch): (String, Option<char>) = match event.code {
        KeyCode::Char(' ') => ("space".into(), Some(' ')),
        KeyCode::Char(c) => ("char".into(), Some(c)),
        KeyCode::Enter => ("enter".into(), None),
        KeyCode::Escape => ("esc".into(), None),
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
        KeyCode::Function(n) => (format!("f{n}"), None),
        _ => ("unknown".into(), None),
    };

    let t = lua.create_table()?;

    t.set("kind", "key")?;
    t.set("code", code)?;
    t.set("ch", ch.map(String::from))?;
    t.set("ctrl", event.modifiers.contains(Modifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(Modifiers::ALT))?;
    t.set("shift", event.modifiers.contains(Modifiers::SHIFT) || event.code == KeyCode::BackTab)?;

    Ok(t)
}
