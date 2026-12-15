use std::collections::HashMap;

use crate::fragments::{Char, Cut};
use crate::ops::{self, Name, OpId};
use crate::vector::Vector;

pub(crate) enum Entry {
    Edit(Vec<Cut>),
    Undo(Vec<u64>),
}

struct Record {
    id: OpId,
    seq: u64,
    entry: Entry,
}

// A replica is its log of ops, applied to the empty text in the order they arrived. A version counts
// them: 0 is the empty text in every buffer, and op v is the one that made version v. That index is
// this replica's own, as the index of an event in eg-walker's local order is (Gentle and Kleppmann,
// "Collaborative Text Editing with Eg-walker", 2025: https://arxiv.org/abs/2409.14252). What names an
// op in every replica is its id, and the vector says how many ops of each replica are here.
pub(crate) struct Log {
    replica: u64,
    clock: u64,
    records: Vec<Record>,
    seen: Vector,
    known: HashMap<OpId, u64>,
}

impl Log {
    pub(crate) fn new() -> Self {
        Log { replica: ops::replica(), clock: 0, records: Vec::new(), seen: Vector::default(), known: HashMap::new() }
    }

    pub(crate) fn version(&self) -> u64 {
        self.records.len() as u64
    }

    pub(crate) fn has(&self, v: u64) -> bool {
        0 < v && v <= self.version()
    }

    pub(crate) fn since(&self, v: u64) -> std::ops::RangeInclusive<u64> {
        v + 1..=self.version()
    }

    pub(crate) fn past(&self, theirs: &Vector) -> Vec<u64> {
        let mut versions = Vec::new();

        for v in self.since(0) {
            if self.seq(v) >= theirs.count(self.id(v).replica) {
                versions.push(v);
            }
        }

        versions
    }

    // A Lamport clock: an op made here is stamped past every op this replica has seen
    // (Lamport, "Time, Clocks, and the Ordering of Events in a Distributed System", 1978:
    // https://lamport.azurewebsites.net/pubs/time-clocks.pdf).
    pub(crate) fn stamp(&self) -> OpId {
        OpId { lamport: self.clock + 1, replica: self.replica }
    }

    pub(crate) fn admit(&mut self, id: OpId, entry: Entry) -> u64 {
        self.clock = self.clock.max(id.lamport);
        self.records.push(Record { id, seq: self.seen.count(id.replica), entry });
        self.seen.add(id.replica);
        self.known.insert(id, self.version());

        self.version()
    }

    pub(crate) fn id(&self, v: u64) -> OpId {
        self.record(v).id
    }

    pub(crate) fn seq(&self, v: u64) -> u64 {
        self.record(v).seq
    }

    pub(crate) fn entry(&self, v: u64) -> &Entry {
        &self.record(v).entry
    }

    pub(crate) fn cuts(&self, v: u64) -> &[Cut] {
        match self.entry(v) {
            Entry::Edit(cuts) => cuts,
            Entry::Undo(_) => &[],
        }
    }

    pub(crate) fn undone(&self, v: u64) -> &[u64] {
        match self.entry(v) {
            Entry::Edit(_) => &[],
            Entry::Undo(versions) => versions,
        }
    }

    pub(crate) fn version_of(&self, id: OpId) -> Option<u64> {
        self.known.get(&id).copied()
    }

    pub(crate) fn name(&self, c: Char) -> Name {
        Name { op: self.id(c.insert.0), cut: c.insert.1, at: c.at }
    }

    pub(crate) fn seen(&self) -> &Vector {
        &self.seen
    }

    fn record(&self, v: u64) -> &Record {
        &self.records[v as usize - 1]
    }
}
