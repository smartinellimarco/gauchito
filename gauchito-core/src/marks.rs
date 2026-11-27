use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use crate::log::{Placed, Swallowed};
use crate::pins::{PinId, Pins};
use crate::splice::{Author, Gravity, Splice};

// Owns a namespace. Once no handle is left nobody can read its marks, so they go.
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

// The id of a mark's start pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MarkId(pub usize);

// What a config hangs on a mark: plain values only, copied in and out, so nothing it holds can
// point back at the buffer and keep it alive.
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

pub struct Read<'a> {
    pub id: MarkId,
    pub from: usize,
    pub to: usize,
    pub data: Option<&'a Data>,
}

struct Mark {
    ns: usize,
    end: PinId,
    data: Option<Data>,
}

// The ranges of one buffer that follow its text, each with data the host never looks at, over the
// pins of that buffer.
#[derive(Default)]
pub struct Marks {
    pub(crate) pins: Pins,
    marks: HashMap<PinId, Mark>,
    // The Weak keeps the namespace's allocation, so a new one can't take a dead one's address.
    by_ns: HashMap<usize, (Weak<()>, HashSet<PinId>)>,
}

impl Marks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark(&mut self, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.prune();
        let ends: Vec<(usize, Gravity)> =
            specs.iter().flat_map(|spec| [(spec.from, spec.gravity.0), (spec.to, spec.gravity.1)]).collect();
        let pins = self.pins.add_many(&ends);
        let (_, ids) = self.by_ns.entry(ns.key()).or_insert_with(|| (Rc::downgrade(&ns.0), HashSet::new()));
        let mut made = Vec::new();
        for (spec, ends) in specs.into_iter().zip(pins.chunks(2)) {
            let (start, end) = (ends[0], ends[1]);
            self.pins.pair(start, end);
            self.marks.insert(start, Mark { ns: ns.key(), end, data: spec.data });
            ids.insert(start);
            made.push(MarkId(start.0));
        }
        made
    }

    // All or none: a mark of a live namespace only goes when its config says so, so an id that
    // isn't one of them is a mistake, answered with the first such id.
    pub fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.prune();
        self.check(ns, ids)?;
        for id in ids {
            self.remove(PinId(id.0));
        }
        Ok(())
    }

    // The marks with these ids, in their order; an id that isn't a live mark of `ns` is a mistake.
    pub fn marks(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read<'_>>, MarkId> {
        self.prune();
        self.check(ns, ids)?;
        Ok(ids.iter().map(|id| self.read(PinId(id.0))).collect())
    }

    pub fn clear(&mut self, ns: &Namespace) {
        self.prune();
        self.drop_ns(ns.key());
    }

    // Every mark of `ns` that overlaps [from, to), and an empty one with from <= at < to, sorted.
    pub fn marks_in(&mut self, ns: &Namespace, from: usize, to: usize) -> Vec<Read<'_>> {
        self.prune();
        let mut found: Vec<Read<'_>> = self
            .pins
            .ranges_in(from, to)
            .into_iter()
            .filter(|start| self.marks.get(start).is_some_and(|mark| mark.ns == ns.key()))
            .map(|start| self.read(start))
            .filter(|r| if r.from == r.to { from <= r.from && r.from < to } else { r.from < to && r.to > from })
            .collect();
        found.sort_by_key(|r| (r.from, r.to, r.id));
        found
    }

    // Both ends as they are, crossed or not.
    pub fn ends(&self, id: MarkId) -> (usize, usize) {
        let start = PinId(id.0);
        (self.pins.offset(start), self.pins.offset(self.marks[&start].end))
    }

    // Moves every pin over one splice of a batch, and answers the ones its cut swallowed.
    pub(crate) fn apply(&mut self, splice: &Splice, by: Option<Author>) -> Vec<Swallowed> {
        self.prune();
        self.pins
            .apply(splice, by)
            .into_iter()
            .map(|(pin, at)| Swallowed { pin, at, left: self.left(pin) })
            .collect()
    }

    // The pins an undo brings back that are still here, with where each one is before the batch.
    pub(crate) fn placed(&self, back: &[(PinId, usize)]) -> Vec<Placed> {
        back.iter()
            .filter(|&&(pin, _)| self.pins.has(pin))
            .map(|&(pin, to)| Placed { pin, from: self.pins.offset(pin), to, left: self.left(pin) })
            .collect()
    }

    pub(crate) fn place(&mut self, placed: &[Placed]) {
        self.pins.place(&placed.iter().map(|p| (p.pin, p.to)).collect::<Vec<_>>());
    }

    // Whether text put in at the pin's spot leaves it before. A cursor's pin moves only for its
    // author, which an undo can't know in advance; it counts as staying.
    fn left(&self, pin: PinId) -> bool {
        self.pins.gravity(pin) != Gravity::Right
    }

    fn check(&self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        match ids.iter().find(|id| self.marks.get(&PinId(id.0)).is_none_or(|mark| mark.ns != ns.key())) {
            Some(&id) => Err(id),
            None => Ok(()),
        }
    }

    // A mark whose ends crossed is empty where its end is: it was asked not to grow.
    fn read(&self, start: PinId) -> Read<'_> {
        let mark = &self.marks[&start];
        let (from, to) = (self.pins.offset(start), self.pins.offset(mark.end));
        Read { id: MarkId(start.0), from: from.min(to), to, data: mark.data.as_ref() }
    }

    fn remove(&mut self, start: PinId) {
        let mark = self.marks.remove(&start).expect("a mark is kept until removed");
        if let Some((_, ids)) = self.by_ns.get_mut(&mark.ns) {
            ids.remove(&start);
        }
        self.pins.remove_many(&[start, mark.end]);
    }

    fn drop_ns(&mut self, ns: usize) {
        let Some((_, ids)) = self.by_ns.remove(&ns) else { return };
        let mut pins = Vec::new();
        for start in ids {
            let mark = self.marks.remove(&start).expect("by_ns mirrors the marks");
            pins.extend([start, mark.end]);
        }
        self.pins.remove_many(&pins);
    }

    fn prune(&mut self) {
        let dead: Vec<usize> = self.by_ns.iter().filter(|(_, (ns, _))| ns.strong_count() == 0).map(|(&ns, _)| ns).collect();
        for ns in dead {
            self.drop_ns(ns);
        }
    }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
