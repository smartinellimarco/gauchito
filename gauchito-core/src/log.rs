use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::delta::{Carried, Delta};
use crate::pins::PinId;
use crate::splice::{Author, Gravity, Splice, phi};

// One splice of a batch as it went in: over the text before the batch, with what it cut and the
// pins that were in [p, q].
pub(crate) struct Cut {
    pub(crate) splice: Splice,
    pub(crate) removed: String,
    pub(crate) swallowed: Vec<Swallowed>,
}

// How far past p the pin was, where it landed once the batch was in, and whether its gravity keeps
// it before text put in at its spot.
pub(crate) struct Swallowed {
    pub(crate) pin: PinId,
    pub(crate) at: usize,
    pub(crate) landed: usize,
    pub(crate) left: bool,
}

// `cuts` in the order of the text; `placed`, the pins an undo put back.
struct Batch {
    version: u64,
    by: Option<Author>,
    cuts: Vec<Cut>,
    placed: Vec<Placed>,
}

// Where the pin was before the batch, and where the batch put it.
pub(crate) struct Placed {
    pub(crate) pin: PinId,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) left: bool,
}

// A pin an undo brings back: `at` bytes into the text of its splice, if it is still at `now`, where
// the edits since its cut would have taken it.
pub(crate) struct Brought {
    pub(crate) pin: PinId,
    pub(crate) at: usize,
    pub(crate) version: u64,
    pub(crate) landed: usize,
}

// Every batch a buffer took, by version, from the first one not forgotten.
#[derive(Default)]
pub(crate) struct Log {
    batches: VecDeque<Batch>,
    // Every version up to this one is gone.
    forgotten: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    // The version the buffer starts at, made by no batch.
    Start,
    Forgotten,
}

impl Log {
    pub(crate) fn record(&mut self, version: u64, by: Option<Author>, cuts: Vec<Cut>, placed: Vec<Placed>) {
        self.batches.push_back(Batch { version, by, cuts, placed });
    }

    // Versions follow one another from the first one kept, so the batches after `v` start at an
    // index.
    fn after(&self, v: u64) -> impl Iterator<Item = &Batch> {
        self.batches.range((v - self.forgotten) as usize..)
    }

    pub(crate) fn forget(&mut self, v: u64) {
        while self.batches.front().is_some_and(|b| b.version <= v) {
            self.batches.pop_front();
        }
        self.forgotten = self.forgotten.max(v);
    }

    // Through every batch after `v`, as a pin with that gravity would have gone.
    pub(crate) fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        self.carry(None, pos, v, gravity)
    }

    // Where `pin`, at `pos` once version `v` was in, is now if nobody moved it by hand: every edit
    // since carries it, and an undo that put it back puts it where it did.
    pub(crate) fn follow(&self, pin: PinId, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        self.carry(Some(pin), pos, v, gravity)
    }

    fn carry(&self, pin: Option<PinId>, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        if v < self.forgotten {
            return Err(Missing::Forgotten);
        }
        let mut pos = pos;
        for batch in self.after(v) {
            for cut in batch.cuts.iter().rev() {
                pos = phi(&cut.splice, batch.by, pos, gravity);
            }
            if let Some(placed) = batch.placed.iter().find(|p| Some(p.pin) == pin) {
                pos = placed.to;
            }
        }
        Ok(pos)
    }

    // The splices that take the text as it is now to what it would be without the batches of
    // `versions`, each with the pins it brings back. One pass from the oldest of them: a batch asked
    // for joins the undo, as its inverse followed by what the undo was; any other moves the undo past
    // it. The undo never goes through a batch and then through its inverse, which loses where text
    // that came back had been.
    pub(crate) fn inverse(&self, versions: &[u64]) -> Result<Vec<(Splice, Vec<Brought>)>, Missing> {
        let wanted: BTreeSet<u64> = versions.iter().copied().collect();
        let Some(&first) = wanted.first() else { return Ok(Vec::new()) };
        if first == 0 {
            return Err(Missing::Start);
        }
        if first <= self.forgotten {
            return Err(Missing::Forgotten);
        }
        let mut undo = Delta::default();
        for batch in self.after(first - 1) {
            undo = if wanted.contains(&batch.version) {
                inverse_of(batch).compose(&undo)
            } else {
                undo.transform(&forward_of(batch))
            };
        }
        let splices = undo.splices();
        let oldest = oldest(splices.iter().flat_map(|(_, carried)| carried));
        Ok(splices
            .into_iter()
            .map(|(s, carried)| {
                let mut pins: Vec<Brought> = carried
                    .into_iter()
                    .filter(|c| oldest[&c.pin] == c.version)
                    .map(|c| Brought { pin: c.pin, at: c.at, version: c.version, landed: c.landed })
                    .collect();
                pins.sort_by_key(|b| b.pin);
                pins.dedup_by_key(|b| b.pin);
                (s, pins)
            })
            .collect())
    }
}

fn forward_of(batch: &Batch) -> Delta {
    Delta::from_splices(batch.cuts.iter().map(|c| (&c.splice, Vec::new())))
}

// Over the text after the batch: each cut's new text gives way to what it cut, and its pins, and a
// pin the batch put back goes where it was before.
fn inverse_of(batch: &Batch) -> Delta {
    let mut shift = 0isize;
    let inverses: Vec<Splice> = batch
        .cuts
        .iter()
        .map(|c| {
            let s = &c.splice;
            let p = (s.p() as isize + shift) as usize;
            shift += s.text().len() as isize - (s.q() - s.p()) as isize;
            Splice::new(p, p + s.text().len(), c.removed.clone())
        })
        .collect();
    let pins = batch.cuts.iter().map(|c| {
        c.swallowed
            .iter()
            .map(|w| Carried { pin: w.pin, at: w.at, version: batch.version, landed: w.landed, left: w.left })
            .collect()
    });
    let mut d = Delta::from_splices(inverses.iter().zip(pins));
    for p in &batch.placed {
        if !batch.cuts.iter().any(|c| c.swallowed.iter().any(|w| w.pin == p.pin)) {
            d.mark(p.from, vec![Carried { pin: p.pin, at: 0, version: batch.version, landed: p.to, left: p.left }]);
        }
    }
    d
}

// A pin two undone cuts swallowed goes where the older one found it.
fn oldest<'a>(carried: impl Iterator<Item = &'a Carried>) -> HashMap<PinId, u64> {
    let mut oldest: HashMap<PinId, u64> = HashMap::new();
    for c in carried {
        let entry = oldest.entry(c.pin).or_insert(c.version);
        *entry = (*entry).min(c.version);
    }
    oldest
}

#[cfg(test)]
#[path = "tests/log.rs"]
mod tests;
