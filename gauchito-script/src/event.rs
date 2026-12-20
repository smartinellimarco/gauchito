use mlua::prelude::*;

use gauchito_ui::{Input, KeyCode, KeyEvent, Modifiers, MouseButton, MouseEvent, MouseEventKind};

pub(crate) enum Event {
    Input(Input),
    Signal(&'static str),
    Posted(LuaTable),
    Failure(String),
}

impl Event {
    pub(crate) fn from_terminal(kind: &str) -> bool {
        matches!(kind, "key" | "mouse" | "resize" | "paste")
    }

    pub(crate) fn kind(&self) -> Option<String> {
        match self {
            Event::Input(Input::Key(_)) => Some("key".into()),
            Event::Input(Input::Mouse(_)) => Some("mouse".into()),
            Event::Input(Input::Resize(..)) => Some("resize".into()),
            Event::Input(Input::Paste(_)) => Some("paste".into()),
            Event::Signal(_) => Some("signal".into()),
            Event::Posted(table) => table.get("kind").ok(),
            Event::Failure(_) => Some("error".into()),
        }
    }

    pub(crate) fn table(self, lua: &Lua) -> LuaResult<LuaTable> {
        let t = lua.create_table()?;

        t.set("kind", self.kind())?;

        match self {
            Event::Input(Input::Key(key)) => fill_key(&t, key)?,
            Event::Input(Input::Mouse(mouse)) => fill_mouse(&t, mouse)?,
            Event::Input(Input::Resize(w, h)) => {
                t.set("w", w)?;
                t.set("h", h)?;
            }
            Event::Input(Input::Paste(text)) => t.set("text", text)?,
            Event::Signal(name) => t.set("name", name)?,
            Event::Posted(table) => return Ok(table),
            Event::Failure(message) => t.set("message", message)?,
        }

        Ok(t)
    }
}

fn fill_mouse(t: &LuaTable, event: MouseEvent) -> LuaResult<()> {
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
    t.set("action", action)?;
    t.set("button", button)?;
    t.set("direction", direction)?;
    t.set("x", event.column)?;
    t.set("y", event.row)?;
    t.set("shift", event.modifiers.contains(Modifiers::SHIFT))?;
    t.set("ctrl", event.modifiers.contains(Modifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(Modifiers::ALT))?;

    Ok(())
}

fn fill_key(t: &LuaTable, event: KeyEvent) -> LuaResult<()> {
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

    t.set("code", code)?;
    t.set("ch", ch.map(String::from))?;
    t.set("ctrl", event.modifiers.contains(Modifiers::CONTROL))?;
    t.set("alt", event.modifiers.contains(Modifiers::ALT))?;
    t.set("shift", event.modifiers.contains(Modifiers::SHIFT) || event.code == KeyCode::BackTab)?;

    Ok(())
}
