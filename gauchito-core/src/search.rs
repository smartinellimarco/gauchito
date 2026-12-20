use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};

use regex_cursor::engines::meta::Regex;
use regex_cursor::{Cursor, Input};
use ropey::{ChunkCursor, Rope};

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

/// Which matches of a range to answer: every one, the first n, or the last n, always in text order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Take {
    All,
    First(usize),
    Last(usize),
}

pub fn search(
    text: &Rope,
    pattern: &str,
    from: usize,
    to: usize,
    take: Take,
    cancelled: &AtomicBool,
) -> anyhow::Result<Vec<(usize, usize)>> {
    let re = Regex::new(pattern)?;
    let chunks = Chunks { cursor: text.chunk_cursor(), len: text.len() };
    let input = Input::new(chunks).range(from..to);
    let mut found = VecDeque::new();

    // Slow: a regex only runs forward, so the last matches cost the whole range, as Helix's
    // backward search does.
    for m in re.find_iter(input) {
        if cancelled.load(Ordering::Relaxed) || take == Take::First(found.len()) {
            break;
        }

        if take == Take::Last(found.len()) {
            found.pop_front();
        }

        found.push_back((m.start(), m.end()));
    }

    if take == Take::Last(0) {
        found.clear();
    }

    Ok(found.into())
}

/// `text` as a pattern that matches itself.
pub fn escape(text: &str) -> String {
    regex_syntax::escape(text)
}

#[cfg(test)]
#[path = "tests/search.rs"]
mod tests;
