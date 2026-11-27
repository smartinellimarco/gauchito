use std::collections::{BTreeMap, HashMap, HashSet};

use ropey::Rope;

use crate::seq::{ItemId, Seq, Width};
use crate::splice::{Gravity, Splice};

#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    Start,
    Forgotten,
}

type Insert = (u64, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Char {
    insert: Insert,
    at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    End,
    After(Char),
    Before(Char),
}

struct Fragment {
    insert: Insert,
    start: usize,
    len: usize,
    deletes: Vec<u64>,
    visible: bool,
}

impl Fragment {
    fn holds(&self, c: Char) -> bool {
        self.insert == c.insert && self.start <= c.at && c.at < self.start + self.len
    }
}

impl Width for Fragment {
    fn width(&self) -> [usize; 3] {
        if self.visible { [self.len, 0, 1] } else { [0, self.len, 1] }
    }
}

pub(crate) struct Fragments {
    seq: Seq<Fragment>,
    by_char: BTreeMap<(Insert, usize), ItemId>,
    hidden: Rope,
    undos: HashMap<u64, Vec<u64>>,
    out: HashSet<u64>,
    forgotten: u64,
}

impl Fragments {
    pub(crate) fn new(len: usize) -> Self {
        let mut fragments = Fragments {
            seq: Seq::new(),
            by_char: BTreeMap::new(),
            hidden: Rope::new(),
            undos: HashMap::new(),
            out: HashSet::new(),
            forgotten: 0,
        };

        fragments.insert(0, (0, 0), len);

        fragments
    }

    pub(crate) fn edit(&mut self, version: u64, cuts: &[(Splice, String)]) {
        for (i, (splice, removed)) in cuts.iter().enumerate() {
            self.delete(splice.p(), splice.q(), version, removed);
            self.insert(splice.p(), (version, i), splice.text().len());
        }
    }

    pub(crate) fn undo(&mut self, version: u64, versions: &[u64], text: &Rope) -> Result<Vec<Splice>, Missing> {
        for &v in versions {
            self.check(v)?;
        }

        self.undos.insert(version, versions.to_vec());
        self.out = self.taken_out(version);

        Ok(self.refresh(text))
    }

    pub(crate) fn forget(&mut self, v: u64) {
        self.forgotten = self.forgotten.max(v);
    }

    pub(crate) fn anchor(&self, pos: usize, gravity: Gravity) -> Anchor {
        if gravity == Gravity::Right {
            return match self.seq.find(pos) {
                Some((id, k)) => Anchor::Before(self.char(id, k)),
                None => Anchor::End,
            };
        }

        if pos == 0 {
            return Anchor::Start;
        }

        match self.seq.find(pos - 1) {
            Some((id, k)) => Anchor::After(self.char(id, k)),
            None => Anchor::End,
        }
    }

    pub(crate) fn after_insert(&self, version: u64, splice: usize, len: usize) -> Anchor {
        Anchor::After(Char { insert: (version, splice), at: len - 1 })
    }

    pub(crate) fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        if v < self.forgotten {
            return Err(Missing::Forgotten);
        }

        let out = self.taken_out(v);
        let anchor = self.anchor_then(pos, gravity, |f| shown_at(f, v, &out));

        Ok(self.place(anchor))
    }

    pub(crate) fn key(&self, anchor: Anchor) -> (usize, usize, bool) {
        let (c, after) = match anchor {
            Anchor::Start => return (0, 0, false),
            Anchor::End => return (usize::MAX, 0, false),
            Anchor::After(c) => (c, true),
            Anchor::Before(c) => (c, false),
        };

        match self.holder(c) {
            Some(id) => (self.seq.offset(id)[2] + 1, c.at, after),
            None if after => (0, 0, false),
            None => (usize::MAX, 0, false),
        }
    }

    pub(crate) fn place(&self, anchor: Anchor) -> usize {
        let (c, after) = match anchor {
            Anchor::Start => return 0,
            Anchor::End => return self.seq.width()[0],
            Anchor::After(c) => (c, true),
            Anchor::Before(c) => (c, false),
        };

        let Some(id) = self.holder(c) else {
            return if after { 0 } else { self.seq.width()[0] };
        };

        let f = self.seq.get(id);

        if f.visible {
            return self.seq.offset(id)[0] + c.at - f.start + usize::from(after);
        }

        self.seq.offset(id)[0]
    }

    fn check(&self, v: u64) -> Result<(), Missing> {
        if v == 0 {
            return Err(Missing::Start);
        }

        if v <= self.forgotten {
            return Err(Missing::Forgotten);
        }

        Ok(())
    }

    fn taken_out(&self, upto: u64) -> HashSet<u64> {
        let mut undos: Vec<u64> = self.undos.keys().copied().filter(|&u| u <= upto).collect();
        let mut out = HashSet::new();

        undos.sort();

        for undo in undos.into_iter().rev() {
            if !out.contains(&undo) {
                out.extend(&self.undos[&undo]);
            }
        }

        out
    }

    fn shows(&self, f: &Fragment) -> bool {
        !self.out.contains(&f.insert.0) && f.deletes.iter().all(|d| self.out.contains(d))
    }

    fn char(&self, id: ItemId, k: usize) -> Char {
        let f = self.seq.get(id);

        Char { insert: f.insert, at: f.start + k }
    }

    fn holder(&self, c: Char) -> Option<ItemId> {
        let (_, &id) = self.by_char.range(..=(c.insert, c.at)).next_back()?;

        self.seq.get(id).holds(c).then_some(id)
    }

    fn delete(&mut self, p: usize, q: usize, version: u64, removed: &str) {
        if p == q {
            return;
        }

        let mut at_id = self.seek(p);
        let end = self.seek(q);
        let mut at = 0;

        while at_id != end {
            let id = at_id.expect("a cut ends inside the text");

            if self.seq.get(id).visible {
                let len = self.seq.get(id).len;

                self.hide(id, &removed[at..at + len]);
                self.seq.update(id, |f| f.deletes.push(version));
                at += len;
            }

            at_id = self.seq.next(id);
        }
    }

    fn insert(&mut self, p: usize, insert: Insert, len: usize) {
        if len == 0 {
            return;
        }

        let at = self.seek(p);
        let id = self.seq.insert_before(at, Fragment { insert, start: 0, len, deletes: Vec::new(), visible: true });

        self.by_char.insert((insert, 0), id);
    }

    fn seek(&mut self, pos: usize) -> Option<ItemId> {
        match self.seq.find(pos) {
            Some((id, 0)) => Some(id),
            Some((id, k)) => Some(self.split(id, k)),
            None => None,
        }
    }

    fn split(&mut self, id: ItemId, k: usize) -> ItemId {
        let f = self.seq.get(id);
        let right = Fragment {
            insert: f.insert,
            start: f.start + k,
            len: f.len - k,
            deletes: f.deletes.clone(),
            visible: f.visible,
        };
        let key = (right.insert, right.start);

        self.seq.update(id, |f| f.len = k);

        let right = self.seq.insert_after(id, right);

        self.by_char.insert(key, right);

        right
    }

    fn hide(&mut self, id: ItemId, text: &str) {
        let at = self.seq.offset(id)[1];

        self.hidden.insert(at, text);
        self.seq.update(id, |f| f.visible = false);
    }

    fn show(&mut self, id: ItemId) -> String {
        let at = self.seq.offset(id)[1];
        let len = self.seq.get(id).len;
        let text = self.hidden.slice(at..at + len).to_string();

        self.hidden.remove(at..at + len);
        self.seq.update(id, |f| f.visible = true);

        text
    }

    fn refresh(&mut self, text: &Rope) -> Vec<Splice> {
        let mut changes: Vec<(usize, usize, String)> = Vec::new();
        let mut old = 0;

        for id in self.seq.ids() {
            let f = self.seq.get(id);
            let (visible, len, shows) = (f.visible, f.len, self.shows(f));

            if visible == shows {
                if visible {
                    old += len;
                }

                continue;
            }

            if changes.last().is_none_or(|c| c.1 != old) {
                changes.push((old, old, String::new()));
            }

            if visible {
                self.hide(id, &text.slice(old..old + len).to_string());
                changes.last_mut().expect("just pushed or touching").1 += len;
                old += len;
            } else {
                let shown = self.show(id);

                changes.last_mut().expect("just pushed or touching").2.push_str(&shown);
            }
        }

        let mut splices = Vec::new();

        for (p, q, text) in changes {
            splices.push(Splice::new(p, q, text));
        }

        splices
    }

    fn anchor_then(&self, pos: usize, gravity: Gravity, shown: impl Fn(&Fragment) -> bool) -> Anchor {
        let right = gravity == Gravity::Right;

        if pos == 0 && !right {
            return Anchor::Start;
        }

        let target = if right { pos } else { pos - 1 };
        let mut at = 0;

        for id in self.seq.ids() {
            let f = self.seq.get(id);

            if !shown(f) {
                continue;
            }

            if target < at + f.len {
                let c = Char { insert: f.insert, at: f.start + target - at };

                return if right { Anchor::Before(c) } else { Anchor::After(c) };
            }

            at += f.len;
        }

        Anchor::End
    }
}

fn shown_at(f: &Fragment, v: u64, out: &HashSet<u64>) -> bool {
    let deleted = f.deletes.iter().any(|&d| d <= v && !out.contains(&d));

    f.insert.0 <= v && !out.contains(&f.insert.0) && !deleted
}

#[cfg(test)]
#[path = "tests/fragments.rs"]
mod tests;
