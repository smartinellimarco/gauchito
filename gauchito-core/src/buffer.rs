use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::log::{Cut, Log, Missing, Placed, Swallowed};
use crate::marks::Marks;
use crate::pins::{PinId, Pins};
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
    pub text: Rope,
    pub pins: Pins, // Every apply projects every pin, whoever made the edit.
    pub marks: Marks,   // Their ends are pins, so they follow the text with the rest.
    pub version: u64,   // Moves once per batch.
    log: Log,
}

// A pin a splice of the batch brings back, `at` bytes from where that splice's text starts, if it
// is still at `now`: where its cut left it, carried by every edit since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Back {
    pub splice: usize,
    pub pin: PinId,
    pub at: isize,
    pub now: usize,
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
            text: Rope::new(),
            pins: Pins::new(),
            marks: Marks::new(),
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

    // `by` is who makes the edit: pins with that author's gravity end up after what it inserts.
    // Answers the new version, or None for an empty batch, which changes nothing. Every batch goes
    // in the log, with what it cut and the pins each cut swallowed.
    //
    // `back` is the pins an undo brings back. Only a pin still where its cut left it goes back into
    // the text: one moved by hand since, or let go, stays put.
    pub fn apply(&mut self, batch: &[Splice], by: Option<Author>, back: &[Back]) -> Option<u64> {
        assert!(is_batch(batch), "the splices of a batch don't overlap");

        if batch.is_empty() {
            return None;
        }

        let back: Vec<Back> = back
            .iter()
            .copied()
            .filter(|b| self.pins.offset_of(b.pin) == Some(b.now))
            .collect();
        let before: Vec<usize> = back.iter().map(|b| b.now).collect();

        // A pin two cuts of the batch swallow, as it lands from one into the next, belongs to the
        // first: that one knows where it was before the batch.
        let mut cuts: Vec<Option<Cut>> = (0..batch.len()).map(|_| None).collect();
        let mut seen = HashSet::new();
        for i in ordered(batch) {
            let splice = &batch[i];
            let removed = splice.apply(&mut self.text).text().to_string();
            let swallowed = self
                .pins
                .apply(splice, by)
                .into_iter()
                .filter(|&(id, _)| seen.insert(id))
                // Where it lands and which side it keeps are read once the whole batch is in.
                .map(|(pin, at)| Swallowed { pin, at, landed: 0, left: false })
                .collect();
            cuts[i] = Some(Cut { splice: splice.clone(), removed, swallowed });
        }
        let mut cuts: Vec<Cut> = cuts.into_iter().map(|c| c.expect("every splice was applied")).collect();
        // In the order of the text; inserts at one spot keep the order given, as the text does.
        cuts.sort_by_key(|c| (c.splice.p(), c.splice.q()));

        let starts = starts(batch);
        let placed: Vec<Placed> = back
            .iter()
            .zip(before)
            .map(|(b, from)| Placed {
                pin: b.pin,
                from,
                to: (starts[b.splice] as isize + b.at) as usize,
                left: self.left(b.pin),
            })
            .collect();
        self.pins.place(&placed.iter().map(|p| (p.pin, p.to)).collect::<Vec<_>>());

        // Where each swallowed pin landed, read once the whole batch is in, pins put back included.
        for cut in &mut cuts {
            for w in &mut cut.swallowed {
                w.landed = self.pins.offset_of(w.pin).expect("a swallowed pin is still in the tree");
                w.left = self.left(w.pin);
            }
        }

        self.version += 1;
        self.log.record(self.version, by, cuts, placed);
        Some(self.version)
    }

    // Whether text put in at the pin's spot leaves it before. A cursor's pin moves only for its
    // author, which an undo can't know in advance; it counts as staying.
    fn left(&self, pin: PinId) -> bool {
        !matches!(self.pins.gravity_of(pin), Some(Gravity::Right))
    }

    // Splices that take the text as it is now to what it would be without the batches of
    // `versions`, and the pins they bring back. Applied with `apply`, before any other edit.
    //
    // Each splice is cut down to what changes: an undo of an edit and of its undo puts back the
    // text that is there, and replacing it would swallow every pin on it, someone else's cursor too.
    // One that changes nothing goes, unless it brings a pin back.
    pub fn inverse(&self, versions: &[u64]) -> Result<(Vec<Splice>, Vec<Back>), Missing> {
        let mut splices = Vec::new();
        let mut back = Vec::new();
        for (s, pins) in self.log.inverse(versions)? {
            let old = self.text.slice(s.p()..s.q()).to_string();
            let (pre, post) = affixes(&old, s.text());
            let mut brought = Vec::new();
            for b in pins {
                let Some(gravity) = self.pins.gravity_of(b.pin) else { continue };
                let now = self.log.follow(b.pin, b.landed, b.version, gravity)?;
                brought.push(Back { splice: splices.len(), pin: b.pin, at: b.at as isize - pre as isize, now });
            }
            let cut = Splice::new(s.p() + pre, s.q() - post, s.text()[pre..s.text().len() - post].to_string());
            if cut.is_identity() && brought.is_empty() {
                continue;
            }
            back.extend(brought);
            splices.push(cut);
        }
        Ok((splices, back))
    }

    // Where `pos` at version `v` is now, as a pin with that gravity would have gone.
    pub fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        self.log.map(pos, v, gravity)
    }

    // Drops the log up to `v`: `map` from `v` still works, an inverse of it doesn't.
    pub fn forget(&mut self, v: u64) {
        self.log.forget(v);
    }

    // Takes the new text in through the edits that differ, so pins stay on the text they were on.
    pub fn replace(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        let new = utf8(bytes)?;
        let old = self.text.to_string();

        self.apply(&crate::diff::splices(&old, new), None, &[]);

        Ok(())
    }
}

// How many bytes `a` and `b` share at the start and, apart from those, at the end, on char
// boundaries of both.
fn affixes(a: &str, b: &str) -> (usize, usize) {
    let fits = |n: usize| a.is_char_boundary(n) && b.is_char_boundary(n);
    let mut pre = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !fits(pre) {
        pre -= 1;
    }
    let (a, b) = (&a[pre..], &b[pre..]);
    let fits = |n: usize| a.is_char_boundary(a.len() - n) && b.is_char_boundary(b.len() - n);
    let mut post = a.bytes().rev().zip(b.bytes().rev()).take_while(|(x, y)| x == y).count();
    while !fits(post) {
        post -= 1;
    }
    (pre, post)
}

// Where each splice's text starts once the whole batch is in.
fn starts(batch: &[Splice]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..batch.len()).collect();
    order.sort_by_key(|&i| (batch[i].p(), batch[i].q()));
    let mut out = vec![0; batch.len()];
    let mut shift = 0isize;
    for i in order {
        let s = &batch[i];
        out[i] = (s.p() as isize + shift) as usize;
        shift += s.text().len() as isize - (s.q() - s.p()) as isize;
    }
    out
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
