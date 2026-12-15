use std::cmp::min_by_key;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::fragments::{Anchor, Fragments};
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

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Boolean(bool),
    Integer(i64),
    Number(f64),
    String(Vec<u8>),
    Table(Vec<(Data, Data)>),
}

pub struct Spec {
    pub from: usize,
    pub to: usize,
    pub gravity: (Gravity, Gravity),
    pub data: Option<Data>,
}

pub struct Read {
    pub id: MarkId,
    pub from: usize,
    pub to: usize,
    pub data: Option<Rc<Data>>,
}

struct Mark {
    from: Anchor,
    to: Anchor,
    data: Option<Rc<Data>>,
}

struct Lane {
    ns: Weak<()>,
    marks: HashMap<MarkId, Mark>,
    stab: Option<Stab<MarkId>>,
}

// A weak table keyed by the address of a namespace. The Weak a lane keeps says when its namespace
// died, and holds the allocation meanwhile, so a new namespace cannot be given a dead one's address:
// https://doc.rust-lang.org/std/rc/struct.Weak.html
#[derive(Default)]
pub struct Marks {
    next: usize,
    lanes: HashMap<usize, Lane>,
}

impl Marks {
    pub(crate) fn mark(&mut self, text: &Fragments, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.lanes.retain(|_, lane| lane.ns.strong_count() > 0);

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

    pub(crate) fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.lookup(ns, ids)?;

        let Some(lane) = self.lanes.get_mut(&ns.key()) else { return Ok(()) };

        for id in ids {
            lane.marks.remove(id);
        }

        lane.stab = None;

        Ok(())
    }

    pub(crate) fn marks(&self, text: &Fragments, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read>, MarkId> {
        let mut reads = Vec::new();

        for (&id, mark) in ids.iter().zip(self.lookup(ns, ids)?) {
            reads.push(read(text, id, mark));
        }

        Ok(reads)
    }

    pub(crate) fn clear(&mut self, ns: &Namespace) {
        self.lanes.remove(&ns.key());
    }

    pub(crate) fn marks_in(&mut self, text: &Fragments, ns: &Namespace, from: usize, to: usize) -> Vec<Read> {
        assert!(from <= to, "a window ends at or after its start");

        let Some(lane) = self.lanes.get_mut(&ns.key()) else { return Vec::new() };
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
            found.push(read(text, id, &marks[&id]));
        }

        found.sort_by_key(|r| (r.from, r.to, r.id));

        found
    }

    pub(crate) fn anchors(&self) -> Vec<(Anchor, Anchor, Option<Rc<Data>>)> {
        let mut held: Vec<(&MarkId, &Mark)> = Vec::new();
        let mut all = Vec::new();

        for lane in self.lanes.values() {
            if lane.ns.strong_count() > 0 {
                held.extend(&lane.marks);
            }
        }

        held.sort_by_key(|&(id, _)| id);

        for (_, mark) in held {
            all.push((mark.from, mark.to, mark.data.clone()));
        }

        all
    }

    pub(crate) fn ends(&self, text: &Fragments, ns: &Namespace, id: MarkId) -> (usize, usize) {
        let mark = &self.lanes[&ns.key()].marks[&id];

        (text.place(mark.from), text.place(mark.to))
    }

    fn lookup(&self, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<&Mark>, MarkId> {
        let lane = self.lanes.get(&ns.key());
        let mut marks = Vec::new();

        for &id in ids {
            marks.push(lane.and_then(|lane| lane.marks.get(&id)).ok_or(id)?);
        }

        Ok(marks)
    }
}

fn read(text: &Fragments, id: MarkId, mark: &Mark) -> Read {
    Read { id, from: text.place(mark.from), to: text.place(mark.to), data: mark.data.clone() }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
