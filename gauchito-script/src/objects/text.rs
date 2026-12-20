use mlua::prelude::*;

use super::LuaBuffer;

pub(crate) enum Text {
    Bytes(Vec<u8>),
    Rope(ropey::Rope, usize, usize),
}

impl Text {
    pub(crate) fn read(value: LuaValue, what: &str) -> LuaResult<Text> {
        let (buf, from, to): (LuaValue, Option<usize>, Option<usize>) = match value {
            LuaValue::String(s) => return Ok(Text::Bytes(s.as_bytes().to_vec())),
            LuaValue::Table(t) => (t.get(1)?, t.get(2)?, t.get(3)?),
            other => (other, None, None),
        };
        let Some(buf) = buf.as_userdata().and_then(|handle| handle.borrow::<LuaBuffer>().ok()) else {
            return Err(LuaError::runtime(format!("{what}: a string, a buffer or {{ buf, from, to }}")));
        };
        let buf = buf.0.borrow();
        let (from, to) = LuaBuffer::range(&buf, from.unwrap_or(0), to.unwrap_or(buf.text().len()), what)?;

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
