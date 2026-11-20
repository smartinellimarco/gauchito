use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::pins::{Pin, PinId, Pins};
use crate::splice::Gravity;

static NEXT_NS: AtomicUsize = AtomicUsize::new(1);

// Namespaces whose handle is gone, for every buffer to drop their marks at its next call.
static DEAD: Mutex<Vec<NsId>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NsId(usize);

// Owns a namespace. Once no handle is left nobody can read its marks, so they go.
#[derive(Debug)]
pub struct Namespace(NsId);

impl Namespace {
    pub fn new() -> Self {
        Namespace(NsId(NEXT_NS.fetch_add(1, Ordering::Relaxed)))
    }

    pub fn id(&self) -> NsId {
        self.0
    }
}

impl Default for Namespace {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Namespace {
    fn drop(&mut self) {
        DEAD.lock().expect("nothing panics holding it").push(self.0);
    }
}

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
    ns: NsId,
    from: Pin,
    to: Pin,
    data: Option<Data>,
}

// The ranges of one buffer that follow its text, each with data the host never looks at.
pub struct Marks {
    next_id: usize,
    marks: HashMap<MarkId, Mark>,
    by_pin: HashMap<PinId, MarkId>,
    by_ns: HashMap<NsId, HashSet<MarkId>>,
    seen_dead: usize,
}

impl Default for Marks {
    fn default() -> Self {
        Marks {
            next_id: 0,
            marks: HashMap::new(),
            by_pin: HashMap::new(),
            by_ns: HashMap::new(),
            seen_dead: DEAD.lock().expect("nothing panics holding it").len(),
        }
    }
}

impl Marks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark(&mut self, t: &mut Pins, ns: NsId, specs: Vec<Spec>) -> Vec<MarkId> {
        self.prune();
        let ends: Vec<(usize, Gravity)> =
            specs.iter().flat_map(|spec| [(spec.from, spec.gravity.0), (spec.to, spec.gravity.1)]).collect();
        let mut pins = t.add_many(&ends).into_iter();
        specs
            .into_iter()
            .map(|spec| {
                let id = MarkId(self.next_id);
                self.next_id += 1;
                let (from, to) = (pins.next().expect("two per mark"), pins.next().expect("two per mark"));
                t.pair(&from, &to);
                self.by_pin.insert(from.id(), id);
                self.by_pin.insert(to.id(), id);
                self.by_ns.entry(ns).or_default().insert(id);
                let mark = Mark {
                    ns,
                    from,
                    to,
                    data: spec.data,
                };
                self.marks.insert(id, mark);
                id
            })
            .collect()
    }

    // All or none: a mark of a live namespace only goes when its config says so, so an id that
    // isn't one of them is a mistake, answered with the first such id.
    pub fn unmark(&mut self, ns: NsId, ids: &[MarkId]) -> Result<(), MarkId> {
        self.prune();
        if let Some(&id) = ids.iter().find(|id| self.marks.get(id).is_none_or(|mark| mark.ns != ns)) {
            return Err(id);
        }
        for &id in ids {
            self.remove(id);
        }
        Ok(())
    }

    // The marks with these ids, in their order; an id that isn't a live mark of `ns` is a mistake.
    pub fn marks(&mut self, t: &Pins, ns: NsId, ids: &[MarkId]) -> Result<Vec<Read<'_>>, MarkId> {
        self.prune();
        if let Some(&id) = ids.iter().find(|id| self.marks.get(id).is_none_or(|mark| mark.ns != ns)) {
            return Err(id);
        }
        Ok(ids.iter().map(|&id| self.read(t, id)).collect())
    }

    pub fn clear(&mut self, ns: NsId) {
        self.prune();
        self.drop_ns(ns);
    }

    // Every mark of `ns` that overlaps [from, to), and an empty one with from <= at < to, sorted.
    pub fn marks_in(&mut self, t: &mut Pins, ns: NsId, from: usize, to: usize) -> Vec<Read<'_>> {
        self.prune();
        let crossing = t.crossing(from).into_iter().map(|(start, _)| start);
        let mut ids: Vec<MarkId> = crossing
            .chain(t.pins_in(from, to))
            .filter_map(|pin| self.by_pin.get(&pin).copied())
            .filter(|id| self.marks[id].ns == ns)
            .collect();
        ids.sort();
        ids.dedup();
        let mut found: Vec<Read<'_>> = ids
            .into_iter()
            .map(|id| self.read(t, id))
            .filter(|r| if r.from == r.to { from <= r.from && r.from < to } else { r.from < to && r.to > from })
            .collect();
        found.sort_by_key(|r| (r.from, r.to, r.id));
        found
    }

    // A mark whose ends crossed is empty where its end is: it was asked not to grow.
    fn read(&self, t: &Pins, id: MarkId) -> Read<'_> {
        let mark = &self.marks[&id];
        let (from, to) = (t.offset(&mark.from), t.offset(&mark.to));
        Read {
            id,
            from: from.min(to),
            to,
            data: mark.data.as_ref(),
        }
    }

    fn remove(&mut self, id: MarkId) {
        let mark = self.marks.remove(&id).expect("a mark is kept until removed");
        self.by_pin.remove(&mark.from.id());
        self.by_pin.remove(&mark.to.id());
        if let Some(ids) = self.by_ns.get_mut(&mark.ns) {
            ids.remove(&id);
        }
    }

    fn drop_ns(&mut self, ns: NsId) {
        for id in self.by_ns.remove(&ns).unwrap_or_default() {
            let mark = self.marks.remove(&id).expect("by_ns mirrors the marks");
            self.by_pin.remove(&mark.from.id());
            self.by_pin.remove(&mark.to.id());
        }
    }

    fn prune(&mut self) {
        let dead: Vec<NsId> = DEAD.lock().expect("nothing panics holding it")[self.seen_dead..].to_vec();
        self.seen_dead += dead.len();
        for ns in dead {
            self.drop_ns(ns);
        }
    }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
