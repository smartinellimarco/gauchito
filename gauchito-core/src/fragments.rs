use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use ropey::Rope;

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
    text: String,
}

impl Fragment {
    fn holds(&self, c: Char) -> bool {
        self.insert == c.insert && self.start <= c.at && c.at < self.start + self.len
    }
}

struct Index {
    starts: Vec<usize>,
    len: usize,
    by_insert: HashMap<Insert, Vec<usize>>,
}

#[derive(Default)]
pub(crate) struct Fragments {
    list: Vec<Fragment>,
    undos: HashMap<u64, Vec<u64>>,
    out: HashSet<u64>,
    forgotten: u64,
    index: OnceCell<Index>,
}

impl Fragments {
    pub(crate) fn new(len: usize) -> Self {
        let mut fragments = Fragments::default();

        if len > 0 {
            fragments.list.push(Fragment {
                insert: (0, 0),
                start: 0,
                len,
                deletes: Vec::new(),
                visible: true,
                text: String::new(),
            });
        }

        fragments
    }

    pub(crate) fn edit(&mut self, version: u64, cuts: &[(Splice, String)]) {
        self.index = OnceCell::new();

        for (i, (splice, removed)) in cuts.iter().enumerate() {
            self.delete(splice.p(), splice.q(), version, removed);
            self.insert(splice.p(), (version, i), splice.text().len());
        }
    }

    pub(crate) fn undo(&mut self, version: u64, versions: &[u64], text: &Rope) -> Result<Vec<Splice>, Missing> {
        for &v in versions {
            self.check(v)?;
        }

        self.index = OnceCell::new();
        self.undos.insert(version, versions.to_vec());
        self.out = self.taken_out(version);

        Ok(self.refresh(text))
    }

    pub(crate) fn forget(&mut self, v: u64) {
        self.forgotten = self.forgotten.max(v);
    }

    pub(crate) fn anchor(&self, pos: usize, gravity: Gravity) -> Anchor {
        self.anchor_where(pos, gravity, |f| f.visible)
    }

    pub(crate) fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        if v < self.forgotten {
            return Err(Missing::Forgotten);
        }

        let out = self.taken_out(v);
        let anchor = self.anchor_where(pos, gravity, |f| self.shown_at(f, v, &out));

        Ok(self.resolve(&[anchor])[0])
    }

    pub(crate) fn resolve(&self, anchors: &[Anchor]) -> Vec<usize> {
        let index = self.index.get_or_init(|| self.build_index());
        let mut out = Vec::new();

        for &anchor in anchors {
            out.push(self.place(index, anchor));
        }

        out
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

    fn shown_at(&self, f: &Fragment, v: u64, out: &HashSet<u64>) -> bool {
        let deleted = f.deletes.iter().any(|&d| d <= v && !out.contains(&d));

        f.insert.0 <= v && !out.contains(&f.insert.0) && !deleted
    }

    fn delete(&mut self, p: usize, q: usize, version: u64, removed: &str) {
        if p == q {
            return;
        }

        let from = self.seek(p);
        let to = self.seek(q);
        let mut at = 0;

        for f in &mut self.list[from..to] {
            if !f.visible {
                continue;
            }

            f.deletes.push(version);
            f.visible = false;
            f.text = removed[at..at + f.len].to_string();
            at += f.len;
        }
    }

    fn insert(&mut self, p: usize, insert: Insert, len: usize) {
        if len == 0 {
            return;
        }

        let i = self.seek(p);
        let fragment = Fragment { insert, start: 0, len, deletes: Vec::new(), visible: true, text: String::new() };

        self.list.insert(i, fragment);
    }

    fn seek(&mut self, pos: usize) -> usize {
        let mut at = 0;

        for i in 0..self.list.len() {
            let f = &self.list[i];

            if !f.visible {
                continue;
            }

            if at == pos {
                return i;
            }

            if pos < at + f.len {
                self.split(i, pos - at);

                return i + 1;
            }

            at += f.len;
        }

        self.list.len()
    }

    fn split(&mut self, i: usize, k: usize) {
        let f = &mut self.list[i];
        let text = if f.text.is_empty() { String::new() } else { f.text.split_off(k) };
        let right = Fragment {
            insert: f.insert,
            start: f.start + k,
            len: f.len - k,
            deletes: f.deletes.clone(),
            visible: f.visible,
            text,
        };

        f.len = k;
        self.list.insert(i + 1, right);
    }

    fn refresh(&mut self, text: &Rope) -> Vec<Splice> {
        let mut changes: Vec<(usize, usize, String)> = Vec::new();
        let mut old = 0;

        for i in 0..self.list.len() {
            let shows = self.shows(&self.list[i]);
            let f = &mut self.list[i];

            if f.visible == shows {
                if f.visible {
                    old += f.len;
                }

                continue;
            }

            if changes.last().is_none_or(|c| c.1 != old) {
                changes.push((old, old, String::new()));
            }

            let change = changes.last_mut().expect("just pushed or touching");

            if f.visible {
                f.text = text.slice(old..old + f.len).to_string();
                change.1 += f.len;
                old += f.len;
            } else {
                change.2.push_str(&f.text);
                f.text.clear();
            }

            f.visible = shows;
        }

        let mut splices = Vec::new();

        for (p, q, text) in changes {
            splices.push(Splice::new(p, q, text));
        }

        splices
    }

    fn anchor_where(&self, pos: usize, gravity: Gravity, shown: impl Fn(&Fragment) -> bool) -> Anchor {
        let right = gravity == Gravity::Right;

        if pos == 0 && !right {
            return Anchor::Start;
        }

        let target = if right { pos } else { pos - 1 };
        let mut at = 0;

        for f in &self.list {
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

    fn build_index(&self) -> Index {
        let mut starts = Vec::new();
        let mut by_insert: HashMap<Insert, Vec<usize>> = HashMap::new();
        let mut at = 0;

        for (i, f) in self.list.iter().enumerate() {
            starts.push(at);
            by_insert.entry(f.insert).or_default().push(i);

            if f.visible {
                at += f.len;
            }
        }

        Index { starts, len: at, by_insert }
    }

    fn place(&self, index: &Index, anchor: Anchor) -> usize {
        let (c, after) = match anchor {
            Anchor::Start => return 0,
            Anchor::End => return index.len,
            Anchor::After(c) => (c, true),
            Anchor::Before(c) => (c, false),
        };

        let Some(i) = self.holder(index, c) else {
            return if after { 0 } else { index.len };
        };

        let f = &self.list[i];

        if f.visible {
            return index.starts[i] + c.at - f.start + usize::from(after);
        }

        let gone = self.gone(f);
        let joins = |j: usize| !self.list[j].visible || self.list[j].insert.0 >= gone;
        let mut j = i;

        if after {
            while j > 0 && joins(j - 1) {
                j -= 1;
            }

            return index.starts[j];
        }

        while j + 1 < self.list.len() && joins(j + 1) {
            j += 1;
        }

        index.starts.get(j + 1).copied().unwrap_or(index.len)
    }

    fn holder(&self, index: &Index, c: Char) -> Option<usize> {
        let list = index.by_insert.get(&c.insert)?;
        let k = list.partition_point(|&i| self.list[i].start + self.list[i].len <= c.at);

        list.get(k).copied().filter(|&i| self.list[i].holds(c))
    }

    fn gone(&self, f: &Fragment) -> u64 {
        f.deletes.iter().copied().filter(|d| !self.out.contains(d)).min().unwrap_or(f.insert.0)
    }
}

#[cfg(test)]
#[path = "tests/fragments.rs"]
mod tests;
