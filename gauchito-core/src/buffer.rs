use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::log::{Cut, Log, Missing};
use crate::marks::Marks;
use crate::pins::PinId;
use crate::splice::{Author, Gravity, Splice};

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
    pub marks: Marks,
    text: Rope,
    version: u64, // Moves once per batch.
    log: Log,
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
fn ordered(batch: &[Splice]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..batch.len()).rev().collect();

    order.sort_by_key(|&i| std::cmp::Reverse((batch[i].p(), batch[i].q())));

    order
}

impl Buffer {
    pub fn new() -> Self {
        Buffer {
            id: BufferId::next(),
            marks: Marks::new(),
            text: Rope::new(),
            version: 0,
            log: Log::default(),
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

    pub fn text(&self) -> &Rope {
        &self.text
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    // `by` is who makes the edit: pins with that author's gravity end up after what it inserts.
    // Answers the new version, or None for an empty batch, which changes nothing.
    pub fn apply(&mut self, batch: &[Splice], by: Option<Author>) -> Option<u64> {
        assert!(is_batch(batch), "the splices of a batch don't overlap");
        self.commit(batch, by, &[])
    }

    // Takes out the batches of `versions` and brings back the pins their cuts swallowed.
    pub fn undo(&mut self, versions: &[u64], by: Option<Author>) -> Result<Option<u64>, Missing> {
        let (batch, back) = self.log.inverse(versions, &self.text)?;
        Ok(self.commit(&batch, by, &back))
    }

    // Every batch goes in the log, with what each cut took and the pins it swallowed, so an undo
    // can bring both back.
    fn commit(&mut self, batch: &[Splice], by: Option<Author>, back: &[(PinId, usize)]) -> Option<u64> {
        let placed = self.marks.placed(back);
        if batch.is_empty() && placed.is_empty() {
            return None;
        }
        let mut cuts = Vec::new();
        for i in ordered(batch) {
            let splice = &batch[i];
            let removed = splice.apply(&mut self.text).text().to_string();
            let swallowed = self.marks.apply(splice, by);
            cuts.push(Cut { splice: splice.clone(), removed, swallowed });
        }
        self.marks.place(&placed);
        self.version += 1;
        self.log.record(self.version, by, cuts, placed);
        Some(self.version)
    }

    // Where `pos` at version `v` is now, as a pin with that gravity would have gone.
    pub fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        self.log.map(pos, v, gravity)
    }

    // Drops the log up to `v`: `map` from `v` still works, an undo of it doesn't.
    pub fn forget(&mut self, v: u64) {
        self.log.forget(v);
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
