use std::collections::{HashMap, HashSet};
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

struct Lane {
    ns: Weak<()>,
    ids: HashSet<MarkId>,
    stab: Option<Stab<MarkId>>,
}

pub(crate) struct Mark {
    ns: usize,
    from: Anchor,
    to: Anchor,
    data: Option<Rc<Data>>,
}

#[derive(Default)]
pub struct Marks {
    next: usize,
    pub(crate) marks: HashMap<MarkId, Mark>,
    by_ns: HashMap<usize, Lane>,
}

impl Marks {
    pub(crate) fn mark(&mut self, text: &Fragments, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.prune();

        let weak = Rc::downgrade(&ns.0);
        let lane = self.by_ns.entry(ns.key()).or_insert(Lane { ns: weak, ids: HashSet::new(), stab: None });
        let mut made = Vec::new();

        for spec in specs {
            let id = MarkId(self.next);
            let from = text.anchor(spec.from, spec.gravity.0);
            let to = text.anchor(spec.to, spec.gravity.1);

            self.next += 1;
            self.marks.insert(id, Mark { ns: ns.key(), from, to, data: spec.data.map(Rc::new) });
            lane.ids.insert(id);
            made.push(id);
        }

        lane.stab = None;

        made
    }

    pub(crate) fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.prune();
        self.check(ns, ids)?;

        for &id in ids {
            self.remove(id);
        }

        Ok(())
    }

    pub(crate) fn marks(&mut self, text: &Fragments, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read>, MarkId> {
        self.prune();
        self.check(ns, ids)?;

        Ok(self.read(text, ids))
    }

    pub(crate) fn clear(&mut self, ns: &Namespace) {
        self.prune();
        self.drop_ns(ns.key());
    }

    pub(crate) fn marks_in(&mut self, text: &Fragments, ns: &Namespace, from: usize, to: usize) -> Vec<Read> {
        self.prune();

        if from > to {
            return Vec::new();
        }

        let Some(lane) = self.by_ns.get_mut(&ns.key()) else { return Vec::new() };
        let marks = &self.marks;
        let stab = lane.stab.get_or_insert_with(|| {
            let ids: Vec<MarkId> = lane.ids.iter().copied().collect();

            Stab::new(ids, |id| text.key(marks[&id].from).min(text.key(marks[&id].to)), |id| text.key(marks[&id].to))
        });
        let start = |id| text.place(marks[&id].from).min(text.place(marks[&id].to));
        let ids = stab.find(|id| start(id) <= to, |id| text.place(marks[&id].to) >= from);
        let mut found: Vec<Read> = Vec::new();

        for read in self.read(text, &ids) {
            let starts_inside = from <= read.from && read.from <= to;
            let reaches_inside = read.from < from && from < read.to;

            if starts_inside || reaches_inside {
                found.push(read);
            }
        }

        found.sort_by_key(|r| (r.from, r.to, r.id));

        found
    }

    pub(crate) fn anchors(&self) -> Vec<(Anchor, Anchor, Option<Rc<Data>>)> {
        let mut ids: Vec<&MarkId> = self.marks.keys().collect();
        let mut all = Vec::new();

        ids.sort();

        for id in ids {
            let mark = &self.marks[id];

            all.push((mark.from, mark.to, mark.data.clone()));
        }

        all
    }

    pub(crate) fn ends(&self, text: &Fragments, id: MarkId) -> (usize, usize) {
        let mark = &self.marks[&id];

        (text.place(mark.from), text.place(mark.to))
    }

    fn check(&self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        match ids.iter().find(|id| self.marks.get(id).is_none_or(|mark| mark.ns != ns.key())) {
            Some(&id) => Err(id),
            None => Ok(()),
        }
    }

    fn read(&self, text: &Fragments, ids: &[MarkId]) -> Vec<Read> {
        let mut reads = Vec::new();

        for &id in ids {
            let (from, to) = self.ends(text, id);

            reads.push(Read { id, from: from.min(to), to, data: self.marks[&id].data.clone() });
        }

        reads
    }

    fn remove(&mut self, id: MarkId) {
        let mark = self.marks.remove(&id).expect("a mark is kept until removed");

        if let Some(lane) = self.by_ns.get_mut(&mark.ns) {
            lane.ids.remove(&id);
            lane.stab = None;
        }
    }

    fn drop_ns(&mut self, ns: usize) {
        let Some(lane) = self.by_ns.remove(&ns) else { return };

        for id in lane.ids {
            self.remove(id);
        }
    }

    fn prune(&mut self) {
        let dead: Vec<usize> =
            self.by_ns.iter().filter(|(_, lane)| lane.ns.strong_count() == 0).map(|(&ns, _)| ns).collect();

        for ns in dead {
            self.drop_ns(ns);
        }
    }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
