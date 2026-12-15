use std::collections::{BTreeSet, HashMap, HashSet};

use crate::log::Log;

// An undo is an op that names the batches it takes out, and it changes what shows, never the
// sequence: the idea of Logoot-Undo (Weiss, Urso and Molli, "Logoot-Undo: Distributed Collaborative
// Editing System on P2P Networks", 2010: https://inria.hal.science/hal-00450416). The rule here is
// one line: a batch is out when some undo of it is not out itself. So a redo is the undo of an undo,
// and any batch can be taken out, whoever made it and whatever came after.
#[derive(Default)]
pub(crate) struct Undo {
    undos: Vec<u64>,
    undoers: HashMap<u64, Vec<u64>>,
    out: HashSet<u64>,
}

impl Undo {
    pub(crate) fn record(&mut self, log: &Log, version: u64) -> Vec<u64> {
        let mut pending = BTreeSet::new();
        let mut flipped = Vec::new();

        for &v in log.undone(version) {
            self.undoers.entry(v).or_default().push(version);
            pending.insert(v);
        }

        self.undos.push(version);

        while let Some(v) = pending.pop_last() {
            let out = self.undoers[&v].iter().any(|undo| !self.out.contains(undo));

            if out == self.out.contains(&v) {
                continue;
            }

            if out {
                self.out.insert(v);
            } else {
                self.out.remove(&v);
            }

            flipped.push(v);
            pending.extend(log.undone(v));
        }

        flipped
    }

    pub(crate) fn out(&self) -> &HashSet<u64> {
        &self.out
    }

    pub(crate) fn is_out(&self, version: u64) -> bool {
        self.out.contains(&version)
    }

    // The rule from scratch, for the text as it was at a version: `out` is this at the latest one.
    // The slow part it spares: `record` visits only the batches an undo flips, where this walks
    // every undo there ever was, so an undo costs the same however long the history is.
    pub(crate) fn out_at(&self, log: &Log, upto: u64) -> HashSet<u64> {
        let mut out = HashSet::new();

        for &undo in self.undos.iter().rev() {
            if undo <= upto && !out.contains(&undo) {
                out.extend(log.undone(undo));
            }
        }

        out
    }
}
