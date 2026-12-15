use std::cmp::min_by_key;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::buffer::Buffer;
use crate::fragments::Anchor;
use crate::splice::Gravity;
use crate::stab::Stab;

#[derive(Debug, Default)]
pub struct Namespace(Rc<()>);

impl Namespace {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MarkId(pub usize);

pub struct Spec<D> {
    pub from: usize,
    pub to: usize,
    pub gravity: (Gravity, Gravity),
    pub data: Option<D>,
}

pub struct Read<D> {
    pub id: MarkId,
    pub from: usize,
    pub to: usize,
    pub data: Option<Rc<D>>,
}

struct Mark<D> {
    from: Anchor,
    to: Anchor,
    data: Option<Rc<D>>,
}

struct Lane<D> {
    ns: Weak<()>,
    marks: HashMap<MarkId, Mark<D>>,
    stab: Option<Stab<MarkId>>,
}

// The marks of one buffer: ranges that hold on to its text, each two anchors and whatever data its
// owner keeps on it. They sit beside the buffer and read it, and no edit, undo or merge runs any
// code here: an anchor is turned into a position when it is read.
//
// It is a weak table keyed by the address of a namespace. The Weak a lane keeps says when its
// namespace died, and holds the allocation meanwhile, so a new namespace cannot be given a dead
// one's address: https://doc.rust-lang.org/std/rc/struct.Weak.html
pub struct Marks<D> {
    next: usize,
    lanes: HashMap<usize, Lane<D>>,
}

impl<D> Default for Marks<D> {
    fn default() -> Self {
        Marks { next: 0, lanes: HashMap::new() }
    }
}

impl<D> Marks<D> {
    pub fn mark(&mut self, buf: &Buffer, ns: &Namespace, specs: Vec<Spec<D>>) -> Vec<MarkId> {
        self.lanes.retain(|_, lane| lane.ns.strong_count() > 0);

        let text = buf.fragments();
        let weak = Rc::downgrade(&ns.0);
        let lane = self.lanes.entry(ns.key()).or_insert(Lane { ns: weak, marks: HashMap::new(), stab: None });
        let mut made = Vec::new();

        for spec in specs {
            assert!(spec.from <= spec.to, "a mark ends at or after its start");

            let id = MarkId(self.next);
            let to = text.anchor(spec.to, spec.gravity.1);
            let from = min_by_key(text.anchor(spec.from, spec.gravity.0), to, |&end| text.key(end));

            self.next += 1;
            lane.marks.insert(id, Mark { from, to, data: spec.data.map(Rc::new) });
            made.push(id);
        }

        lane.stab = None;

        made
    }

    pub fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.lookup(ns, ids)?;

        let Some(lane) = self.lanes.get_mut(&ns.key()) else { return Ok(()) };

        for id in ids {
            lane.marks.remove(id);
        }

        lane.stab = None;

        Ok(())
    }

    pub fn marks(&self, buf: &Buffer, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read<D>>, MarkId> {
        let mut reads = Vec::new();

        for (&id, mark) in ids.iter().zip(self.lookup(ns, ids)?) {
            reads.push(read(buf, id, mark));
        }

        Ok(reads)
    }

    pub fn clear(&mut self, ns: &Namespace) {
        self.lanes.remove(&ns.key());
    }

    pub fn marks_in(&mut self, buf: &Buffer, ns: &Namespace, from: usize, to: usize) -> Vec<Read<D>> {
        assert!(from <= to, "a window ends at or after its start");

        let Some(lane) = self.lanes.get_mut(&ns.key()) else { return Vec::new() };
        let text = buf.fragments();
        let marks = &lane.marks;
        // The slow part: the index is built whole, a sort of every mark of the namespace, the first
        // time a window is asked after a mark was made or removed. An edit never throws it away.
        let stab = lane.stab.get_or_insert_with(|| {
            let ids: Vec<MarkId> = marks.keys().copied().collect();

            Stab::new(ids, |id| text.key(marks[&id].from), |id| text.key(marks[&id].to))
        });
        let start = |id| text.place(marks[&id].from);
        let end = |id| text.place(marks[&id].to);
        let ids = stab.find(|id| start(id) < from, |id| start(id) <= to, |id| end(id) > from);
        let mut found = Vec::new();

        for id in ids {
            found.push(read(buf, id, &marks[&id]));
        }

        found.sort_by_key(|r| (r.from, r.to, r.id));

        found
    }

    pub fn pins(&self, buf: &Buffer) -> Vec<(String, String, Option<Rc<D>>)> {
        let mut held: Vec<(&MarkId, &Mark<D>)> = Vec::new();
        let mut pins = Vec::new();

        for lane in self.lanes.values() {
            if lane.ns.strong_count() > 0 {
                held.extend(&lane.marks);
            }
        }

        held.sort_by_key(|&(id, _)| id);

        for (_, mark) in held {
            pins.push((buf.anchor_text(mark.from), buf.anchor_text(mark.to), mark.data.clone()));
        }

        pins
    }

    fn lookup(&self, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<&Mark<D>>, MarkId> {
        let lane = self.lanes.get(&ns.key());
        let mut marks = Vec::new();

        for &id in ids {
            marks.push(lane.and_then(|lane| lane.marks.get(&id)).ok_or(id)?);
        }

        Ok(marks)
    }
}

fn read<D>(buf: &Buffer, id: MarkId, mark: &Mark<D>) -> Read<D> {
    let text = buf.fragments();

    Read { id, from: text.place(mark.from), to: text.place(mark.to), data: mark.data.clone() }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
