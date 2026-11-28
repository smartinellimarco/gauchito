use mlua::prelude::*;

use super::LuaBuffer;

// Text a request consumes: a string as given, or a buffer's text, whole or `{ buf, from, to }`,
// taken as a clone of its rope, which costs a pointer, so it never has to cross into Lua.
pub(crate) enum Text {
    Bytes(Vec<u8>),
    Rope(ropey::Rope, usize, usize),
}

impl Text {
    pub(crate) fn read(value: LuaValue, what: &str) -> LuaResult<Text> {
        let (buf, from, to): (LuaUserDataRef<LuaBuffer>, Option<usize>, Option<usize>) = match value {
            LuaValue::String(s) => return Ok(Text::Bytes(s.as_bytes().to_vec())),
            LuaValue::UserData(u) => (u.borrow::<LuaBuffer>()?, None, None),
            LuaValue::Table(t) => (t.get(1)?, t.get(2)?, t.get(3)?),
            _ => return Err(LuaError::runtime(format!("{what}: a string, a buffer or {{ buf, from, to }}"))),
        };
        let buf = buf.0.borrow();
        let len = buf.text().len();
        let to = match to {
            Some(to) => to.min(len),
            None => len,
        };
        let to = LuaBuffer::boundary(&buf, to)?;
        let from = match from {
            Some(from) => from.min(to),
            None => 0,
        };
        let from = LuaBuffer::boundary(&buf, from)?;

        Ok(Text::Rope(buf.text().clone(), from, to))
    }

    pub(crate) fn chunks(&self) -> Vec<&[u8]> {
        match self {
            Text::Bytes(bytes) => vec![bytes],
            Text::Rope(rope, from, to) => {
                let mut chunks = Vec::new();

                for chunk in rope.slice(*from..*to).chunks() {
                    chunks.push(chunk.as_bytes());
                }

                chunks
            }
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.chunks().concat()
    }
}
