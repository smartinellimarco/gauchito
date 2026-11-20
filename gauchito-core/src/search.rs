use std::sync::atomic::{AtomicBool, Ordering};

use regex_cursor::engines::meta::Regex;
use regex_cursor::{Cursor, Input};
use ropey::{ChunkCursor, Rope};

// Ropey's chunks are whole chars, so every regex feature works across them, word boundaries too.
struct Chunks<'a> {
    cursor: ChunkCursor<'a>,
    len: usize,
}

impl Cursor for Chunks<'_> {
    fn chunk(&self) -> &[u8] {
        self.cursor.chunk().as_bytes()
    }

    fn advance(&mut self) -> bool {
        self.cursor.next()
    }

    fn backtrack(&mut self) -> bool {
        self.cursor.prev()
    }

    fn total_bytes(&self) -> Option<usize> {
        Some(self.len)
    }

    fn offset(&self) -> usize {
        self.cursor.byte_offset()
    }
}

// The matches of `pattern` between `from` and `to`, in order, without copying the text. Stops
// early, with what it found, once `cancelled` is set.
pub fn search(
    text: &Rope,
    pattern: &str,
    from: usize,
    to: usize,
    cancelled: &AtomicBool,
) -> anyhow::Result<Vec<(usize, usize)>> {
    let re = Regex::new(pattern)?;
    let chunks = Chunks {
        cursor: text.chunk_cursor(),
        len: text.len(),
    };
    let input = Input::new(chunks).range(from..to);
    let mut found = Vec::new();
    for m in re.find_iter(input) {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        found.push((m.start(), m.end()));
    }
    Ok(found)
}

#[cfg(test)]
#[path = "tests/search.rs"]
mod tests;
