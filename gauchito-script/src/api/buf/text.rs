use mlua::prelude::*;

use super::{LuaBuffer, boundary};

// Text a request consumes: a string as given, or a buffer's text, whole or `{ buf, from, to }`,
// taken as a clone of its rope, which costs a pointer, so it never has to cross into Lua.
pub(crate) enum Text {
    Bytes(Vec<u8>),
    Rope(ropey::Rope, usize, usize),
}

impl Text {
    pub(crate) fn chunks(&self) -> Vec<&[u8]> {
        match self {
            Text::Bytes(bytes) => vec![bytes],
            Text::Rope(rope, from, to) => rope.slice(*from..*to).chunks().map(str::as_bytes).collect(),
        }
    }
}

pub(crate) fn text_of(value: LuaValue, what: &str) -> LuaResult<Text> {
    let (buf, from, to) = match value {
        LuaValue::String(s) => return Ok(Text::Bytes(s.as_bytes().to_vec())),
        LuaValue::UserData(u) => (u.borrow::<LuaBuffer>()?, None, None),
        LuaValue::Table(t) => (t.get::<LuaUserDataRef<LuaBuffer>>(1)?, t.get(2)?, t.get(3)?),
        _ => {
            return Err(LuaError::runtime(format!("{what}: a string, a buffer or {{ buf, from, to }}")));
        }
    };
    let buf = buf.0.borrow();
    let len = buf.text().len();
    let to = boundary(&buf, to.unwrap_or(len).min(len))?;
    let from = boundary(&buf, from.unwrap_or(0).min(to))?;

    Ok(Text::Rope(buf.text().clone(), from, to))
}
