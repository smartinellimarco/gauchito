use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use ropey::Rope;

use crate::delta::{Carried, Delta, Part};
use crate::pins::PinId;
use crate::splice::{Author, Gravity, Splice, phi};

pub(crate) struct Cut {
    pub(crate) splice: Splice,
    pub(crate) removed: String,
    pub(crate) swallowed: Vec<Swallowed>,
}

pub(crate) struct Swallowed {
    pub(crate) pin: PinId,
    pub(crate) at: usize,
    pub(crate) left: bool,
}

struct Batch {
    version: u64,
    by: Option<Author>,
    cuts: Vec<Cut>,
    placed: Vec<Placed>,
}

pub(crate) struct Placed {
    pub(crate) pin: PinId,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) left: bool,
}

pub(crate) type Undo = (Vec<Splice>, Vec<(PinId, usize)>);

#[derive(Default)]
pub(crate) struct Log {
    batches: VecDeque<Batch>,
    forgotten: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    Start,
    Forgotten,
}

impl Log {
    pub(crate) fn record(&mut self, version: u64, by: Option<Author>, mut cuts: Vec<Cut>, placed: Vec<Placed>) {
        let mut seen = HashSet::new();

        for cut in &mut cuts {
            cut.swallowed.retain(|w| seen.insert(w.pin));
        }

        cuts.reverse();
        cuts.sort_by_key(|c| (c.splice.p(), c.splice.q()));
        self.batches.push_back(Batch { version, by, cuts, placed });
    }

    fn after(&self, v: u64) -> impl Iterator<Item = &Batch> {
        self.batches.range((v - self.forgotten) as usize..)
    }

    pub(crate) fn forget(&mut self, v: u64) {
        while self.batches.front().is_some_and(|b| b.version <= v) {
            self.batches.pop_front();
        }

        self.forgotten = self.forgotten.max(v);
    }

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

    pub(crate) fn inverse(&self, versions: &[u64], now: &Rope) -> Result<Undo, Missing> {
        let wanted: BTreeSet<u64> = versions.iter().copied().collect();
        let Some(&first) = wanted.first() else { return Ok((Vec::new(), Vec::new())) };

        if first == 0 {
            return Err(Missing::Start);
        }

        if first <= self.forgotten {
            return Err(Missing::Forgotten);
        }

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
