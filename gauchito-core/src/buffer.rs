use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::marks::Marks;
use crate::pins::Pins;
use crate::splice::{Author, Splice};

static NEXT_BUFFER_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub usize);

impl BufferId {
    pub fn next() -> Self {
        BufferId(NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed))
    }
}

pub struct Buffer {
    pub id: BufferId,
    pub text: Rope,
    pub pins: Pins, // Every apply projects every pin, whoever made the edit.
    pub marks: Marks,   // Their ends are pins, so they follow the text with the rest.
    pub version: u64,   // Moves once per batch.
}

// Every offset speaks about the text before the batch, so no two splices may overlap.
pub fn is_batch(splices: &[Splice]) -> bool {
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|s| (s.p(), s.q()));
    sorted.windows(2).all(|pair| pair[0].q() <= pair[1].p())
}

// Right to left, so each offset still holds when its turn comes: the sequence LSP didChange and
// tree-sitter InputEdit expect. At one spot a cut goes before the inserts, and the inserts go last
// one first, so they end up in the order the caller gave.
fn ordered(batch: &[Splice]) -> Vec<&Splice> {
    let mut order: Vec<&Splice> = batch.iter().rev().collect();

    order.sort_by_key(|s| std::cmp::Reverse((s.p(), s.q())));

    order
}

impl Buffer {
    pub fn new() -> Self {
        Buffer {
            id: BufferId::next(),
            text: Rope::new(),
            pins: Pins::new(),
            marks: Marks::new(),
            version: 0,
        }
    }

    // Nothing is guessed: bytes that aren't UTF-8 are refused.
    pub fn from_utf8(bytes: &[u8]) -> anyhow::Result<Self> {
        Ok(Buffer::from_rope(text_from_utf8(bytes)?))
    }

    pub fn from_rope(text: Rope) -> Self {
        Buffer {
            text,
            ..Buffer::new()
        }
    }

    // `by` is who makes the edit: pins with that author's gravity end up after what it inserts.
    pub fn apply(&mut self, batch: &[Splice], by: Option<Author>) {
        assert!(is_batch(batch), "the splices of a batch don't overlap");

        if batch.is_empty() {
            return;
        }

        for splice in ordered(batch) {
            splice.apply(&mut self.text);
            self.pins.apply(splice, by);
        }

        self.version += 1;
    }

    // Takes the new text in through the edits that differ, so pins stay on the text they were on.
    pub fn replace(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        let new = utf8(bytes)?;
        let old = self.text.to_string();

        self.apply(&crate::diff::splices(&old, new), None);

        Ok(())
    }
}

// Apart from a buffer, so a worker can build the rope and the buffer is made where it lives.
pub fn text_from_utf8(bytes: &[u8]) -> anyhow::Result<Rope> {
    Ok(Rope::from_str(utf8(bytes)?))
}

fn utf8(bytes: &[u8]) -> anyhow::Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| anyhow!("not utf-8"))
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "tests/buffer.rs"]
mod tests;
