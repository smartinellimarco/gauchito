use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use crate::fragments::{Anchor, Fragments};
use crate::splice::{Author, Gravity};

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

pub struct Read<'a> {
    pub id: MarkId,
    pub from: usize,
    pub to: usize,
    pub data: Option<&'a Data>,
}

#[derive(Clone, Copy)]
struct End {
    anchor: Anchor,
    gravity: Gravity,
}

pub(crate) struct Mark {
    ns: usize,
    from: End,
    to: End,
    data: Option<Data>,
}

#[derive(Default)]
pub struct Marks {
    next: usize,
    pub(crate) marks: HashMap<MarkId, Mark>,
    by_ns: HashMap<usize, (Weak<()>, HashSet<MarkId>)>,
    by_author: HashMap<Author, HashSet<MarkId>>,
}

impl Marks {
    pub(crate) fn mark(&mut self, text: &Fragments, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.prune();

        let weak = Rc::downgrade(&ns.0);
        let (_, in_ns) = self.by_ns.entry(ns.key()).or_insert((weak, HashSet::new()));
        let mut made = Vec::new();

        for spec in specs {
            let id = MarkId(self.next);
            let from = End { anchor: text.anchor(spec.from, holds(spec.gravity.0)), gravity: spec.gravity.0 };
            let to = End { anchor: text.anchor(spec.to, holds(spec.gravity.1)), gravity: spec.gravity.1 };

            self.next += 1;

            for gravity in [spec.gravity.0, spec.gravity.1] {
                if let Gravity::Author(author) = gravity {
                    self.by_author.entry(author).or_default().insert(id);
                }
            }

            self.marks.insert(id, Mark { ns: ns.key(), from, to, data: spec.data });
            in_ns.insert(id);
            made.push(id);
        }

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

    pub(crate) fn marks(&mut self, text: &Fragments, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read<'_>>, MarkId> {
        self.prune();
        self.check(ns, ids)?;

        Ok(self.read(text, ids))
    }

    pub(crate) fn clear(&mut self, ns: &Namespace) {
        self.prune();
        self.drop_ns(ns.key());
    }

    pub(crate) fn marks_in(&mut self, text: &Fragments, ns: &Namespace, from: usize, to: usize) -> Vec<Read<'_>> {
        self.prune();

        let ids: Vec<MarkId> = match self.by_ns.get(&ns.key()) {
            Some((_, ids)) => ids.iter().copied().collect(),
            None => Vec::new(),
        };
        let mut found: Vec<Read<'_>> = Vec::new();

        for read in self.read(text, &ids) {
            let overlaps = if read.from == read.to { from <= read.from && read.from < to } else { read.from < to && read.to > from };

            if overlaps {
                found.push(read);
            }
        }

        found.sort_by_key(|r| (r.from, r.to, r.id));

        found
    }

    pub(crate) fn ends(&self, text: &Fragments, id: MarkId) -> (usize, usize) {
        let mark = &self.marks[&id];
        let at = text.resolve(&[mark.from.anchor, mark.to.anchor]);

        (at[0], at[1])
    }

    pub(crate) fn carried(&self, text: &Fragments, author: Author) -> Vec<(MarkId, bool, usize)> {
        let mut ends = Vec::new();

        for &id in self.by_author.get(&author).into_iter().flatten() {
            let mark = &self.marks[&id];
            let (from, to) = self.ends(text, id);

            if mark.from.gravity == Gravity::Author(author) {
                ends.push((id, false, from));
            }

            if mark.to.gravity == Gravity::Author(author) {
                ends.push((id, true, to));
            }
        }

        ends
    }

    pub(crate) fn carry(&mut self, text: &Fragments, id: MarkId, to: bool, pos: usize) {
        let mark = self.marks.get_mut(&id).expect("a carried end is a live mark");
        let end = if to { &mut mark.to } else { &mut mark.from };

        end.anchor = text.anchor(pos, Gravity::Left);
    }

    fn check(&self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        match ids.iter().find(|id| self.marks.get(id).is_none_or(|mark| mark.ns != ns.key())) {
            Some(&id) => Err(id),
            None => Ok(()),
        }
    }

    fn read(&self, text: &Fragments, ids: &[MarkId]) -> Vec<Read<'_>> {
        let mut anchors = Vec::new();

        for id in ids {
            let mark = &self.marks[id];

            anchors.push(mark.from.anchor);
            anchors.push(mark.to.anchor);
        }

        let at = text.resolve(&anchors);
        let mut reads = Vec::new();

        for (i, id) in ids.iter().enumerate() {
            let (from, to) = (at[2 * i], at[2 * i + 1]);

            reads.push(Read { id: *id, from: from.min(to), to, data: self.marks[id].data.as_ref() });
        }

        reads
    }

    fn remove(&mut self, id: MarkId) {
        let mark = self.marks.remove(&id).expect("a mark is kept until removed");

        if let Some((_, ids)) = self.by_ns.get_mut(&mark.ns) {
            ids.remove(&id);
        }

        for gravity in [mark.from.gravity, mark.to.gravity] {
            if let Gravity::Author(author) = gravity
                && let Some(ids) = self.by_author.get_mut(&author)
            {
                ids.remove(&id);
            }
        }
    }

    fn drop_ns(&mut self, ns: usize) {
        let Some((_, ids)) = self.by_ns.remove(&ns) else { return };

        for id in ids {
            self.remove(id);
        }
    }

    fn prune(&mut self) {
        let dead: Vec<usize> = self.by_ns.iter().filter(|(_, (ns, _))| ns.strong_count() == 0).map(|(&ns, _)| ns).collect();

        for ns in dead {
            self.drop_ns(ns);
        }
    }
}

fn holds(gravity: Gravity) -> Gravity {
    match gravity {
        Gravity::Right => Gravity::Right,
        _ => Gravity::Left,
    }
}

#[cfg(test)]
#[path = "tests/marks.rs"]
mod tests;
