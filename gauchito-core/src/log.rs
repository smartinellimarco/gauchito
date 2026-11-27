use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use ropey::Rope;

use crate::delta::{Carried, Delta, Part};
use crate::pins::PinId;
use crate::splice::{Author, Gravity, Splice, phi};

// One splice of a batch as it went in: over the text before the batch, with what it cut and the
// pins that were in [p, q].
pub(crate) struct Cut {
    pub(crate) splice: Splice,
    pub(crate) removed: String,
    pub(crate) swallowed: Vec<Swallowed>,
}

// How far past p the pin was, and whether its gravity keeps it before text put in at its spot.
pub(crate) struct Swallowed {
    pub(crate) pin: PinId,
    pub(crate) at: usize,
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

// The splices of an undo, and each pin it brings back with where it goes.
pub(crate) type Undo = (Vec<Splice>, Vec<(PinId, usize)>);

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
    // `cuts` in the order they went in. A pin two of them swallow, as it lands from one into the
    // next, belongs to the first: that one knows where it was before the batch. Kept in the order of
    // the text; inserts at one spot keep the order given, as the text does.
    pub(crate) fn record(&mut self, version: u64, by: Option<Author>, mut cuts: Vec<Cut>, placed: Vec<Placed>) {
        let mut seen = HashSet::new();
        for cut in &mut cuts {
            cut.swallowed.retain(|w| seen.insert(w.pin));
        }
        cuts.reverse();
        cuts.sort_by_key(|c| (c.splice.p(), c.splice.q()));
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
        if v < self.forgotten {
            return Err(Missing::Forgotten);
        }
        let mut pos = pos;
        for batch in self.after(v) {
            for cut in batch.cuts.iter().rev() {
                pos = phi(&cut.splice, batch.by, pos, gravity);
            }
        }
        Ok(pos)
    }

    // The splices that take `now`, the text as it is, to what it would be without the batches of
    // `versions`, and the pins they bring back, each with its offset once they are in. One pass
    // from the oldest of them: a batch asked for joins the undo, as its inverse followed by what the
    // undo was; a run of others between two of those moves the undo past what the run did as a
    // whole.
    //
    // A run that leaves the text as it found it is skipped. Walking an undo tree is that: after an
    // undo, whatever happens comes back to the same text before the redo. Moving past such a run
    // would be guessing, since positions can't tell taking text out and putting the same back from a
    // move among repeated chars; the text can. A run that changes the text, as someone else's edits
    // do, is moved past.
    pub(crate) fn inverse(&self, versions: &[u64], now: &Rope) -> Result<Undo, Missing> {
        let wanted: BTreeSet<u64> = versions.iter().copied().collect();
        let Some(&first) = wanted.first() else { return Ok((Vec::new(), Vec::new())) };
        if first == 0 {
            return Err(Missing::Start);
        }
        if first <= self.forgotten {
            return Err(Missing::Forgotten);
        }
        // Each run as the version before it and its last one.
        let mut runs: Vec<(u64, u64)> = Vec::new();
        for batch in self.after(first - 1).filter(|b| !wanted.contains(&b.version)) {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == batch.version => *last = batch.version,
                _ => runs.push((batch.version - 1, batch.version)),
            }
        }
        let texts = self.texts(now, first, runs.iter().flat_map(|&(a, b)| [a, b]).collect());
        let closed: HashMap<u64, bool> = runs.iter().map(|&(a, b)| (b, texts[&a] == texts[&b])).collect();
        let mut undo = Delta::default();
        let mut run: Option<Delta> = None;
        let mut runs = runs.into_iter().peekable();
        for batch in self.after(first - 1) {
            if wanted.contains(&batch.version) {
                if let Some(run) = run.take() {
                    undo = undo.transform(&run);
                }
                undo = inverse_of(batch).compose(&undo);
                continue;
            }
            let &(_, last) = runs.peek().expect("a batch not asked for is in a run");
            if batch.version == last {
                runs.next();
            }
            if closed[&last] {
                continue;
            }
            let forward = forward_of(batch);
            run = Some(match run {
                Some(run) => run.compose(&forward),
                None => forward,
            });
        }
        if let Some(run) = run {
            undo = undo.transform(&run);
        }
        let parts = undo.splices();
        let oldest = oldest(parts.iter().flat_map(|(_, _, _, carried)| carried));
        let mut splices = Vec::new();
        let mut back = Vec::new();
        let mut shift = 0isize;
        for (p, cut, text, carried) in parts {
            let start = (p as isize + shift) as usize;
            shift += text.len() as isize - cut as isize;
            for c in carried.into_iter().filter(|c| oldest[&c.pin] == c.version) {
                if !back.iter().any(|&(pin, _)| pin == c.pin) {
                    back.push((c.pin, start + c.at));
                }
            }
            let splice = Splice::new(p, p + cut, text);
            if !splice.is_identity() {
                splices.push(splice);
            }
        }
        Ok((splices, back))
    }
}

impl Log {
    // The text at each of `at`, from `first` - 1 on: `now` with the batches after it taken back, last
    // one first. Each costs what its splices do; the rope copies share their nodes.
    fn texts(&self, now: &Rope, first: u64, at: BTreeSet<u64>) -> HashMap<u64, Rope> {
        let mut text = now.clone();
        let mut out = HashMap::new();
        let last = self.forgotten + self.batches.len() as u64;
        if at.contains(&last) {
            out.insert(last, text.clone());
        }
        for batch in self.batches.iter().rev().take_while(|b| b.version >= first) {
            let mut shift = 0isize;
            let undone: Vec<(usize, usize, &str)> = batch
                .cuts
                .iter()
                .map(|c| {
                    let s = &c.splice;
                    let p = (s.p() as isize + shift) as usize;
                    shift += s.text().len() as isize - (s.q() - s.p()) as isize;
                    (p, p + s.text().len(), c.removed.as_str())
                })
                .collect();
            for &(p, q, removed) in undone.iter().rev() {
                text.remove(p..q);
                text.insert(p, removed);
            }
            if at.contains(&(batch.version - 1)) {
                out.insert(batch.version - 1, text.clone());
            }
        }
        out
    }
}

fn forward_of(batch: &Batch) -> Delta {
    Delta::from_parts(batch.cuts.iter().map(|c| Part {
        p: c.splice.p(),
        deleted: &c.removed,
        inserted: c.splice.text(),
        pins: Vec::new(),
    }))
}

// Over the text after the batch: each cut's new text gives way to what it cut, and its pins, and a
// pin the batch put back goes where it was before.
fn inverse_of(batch: &Batch) -> Delta {
    let mut shift = 0isize;
    let mut d = Delta::from_parts(batch.cuts.iter().map(|c| {
        let s = &c.splice;
        let p = (s.p() as isize + shift) as usize;
        shift += s.text().len() as isize - (s.q() - s.p()) as isize;
        let pins = c
            .swallowed
            .iter()
            .map(|w| Carried { pin: w.pin, at: w.at, version: batch.version, left: w.left })
            .collect();
        Part { p, deleted: s.text(), inserted: &c.removed, pins }
    }));
    for p in &batch.placed {
        if !batch.cuts.iter().any(|c| c.swallowed.iter().any(|w| w.pin == p.pin)) {
            d.mark(p.from, vec![Carried { pin: p.pin, at: 0, version: batch.version, left: p.left }]);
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
