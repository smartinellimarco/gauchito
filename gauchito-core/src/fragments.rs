use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ropey::Rope;

use crate::ops::OpId;
use crate::seq::{ItemId, Seq, Shape, Width};
use crate::splice::{Gravity, Splice};

type Insert = (u64, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Char {
    pub(crate) insert: Insert,
    pub(crate) at: usize,
}

pub(crate) struct Cut {
    pub(crate) after: Option<Char>,
    pub(crate) removed: Vec<(Char, usize)>,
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

pub(crate) struct Piece {
    pub(crate) id: ItemId,
    pub(crate) insert: Insert,
    pub(crate) start: usize,
    pub(crate) len: usize,
    pub(crate) deletes: Vec<u64>,
    pub(crate) visible: bool,
    pub(crate) text: String,
}

pub(crate) struct Fragments {
    seq: Seq<Fragment>,
    by_char: BTreeMap<(Insert, usize), ItemId>,
    hidden: Rope,
    undos: BTreeMap<u64, Vec<u64>>,
    undoers: HashMap<u64, Vec<u64>>,
    out: HashSet<u64>,
}

impl Fragments {
    pub(crate) fn new(len: usize) -> Self {
        let mut fragments = Fragments {
            seq: Seq::new(),
            by_char: BTreeMap::new(),
            hidden: Rope::new(),
            undos: BTreeMap::new(),
            undoers: HashMap::new(),
            out: HashSet::new(),
        };

        fragments.insert(0, (0, 0), len);

        fragments
    }

    pub(crate) fn edit(&mut self, version: u64, cuts: &[(Splice, String)]) -> Vec<Cut> {
        let mut made = Vec::new();

        for (i, (splice, removed)) in cuts.iter().enumerate() {
            let removed = self.delete(splice.p(), splice.q(), version, removed);
            let after = self.insert(splice.p(), (version, i), splice.text().len());

            made.push(Cut { after, removed });
        }

        made
    }

    pub(crate) fn receive(&mut self, version: u64, cuts: &[Cut], texts: &[String], ids: &[OpId]) {
        for (i, cut) in cuts.iter().enumerate() {
            for &(from, len) in &cut.removed {
                self.strike(from, len, version);
            }

            self.integrate((version, i), cut.after, &texts[i], ids);
        }
    }

    pub(crate) fn undone(&mut self, version: u64, versions: Vec<u64>) -> Vec<u64> {
        let mut pending = BTreeSet::new();
        let mut flipped = Vec::new();

        for &v in &versions {
            self.undoers.entry(v).or_default().push(version);
            pending.insert(v);
        }

        self.undos.insert(version, versions);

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

            if let Some(targets) = self.undos.get(&v) {
                pending.extend(targets);
            }
        }

        flipped
    }

    pub(crate) fn byte(&self, insert: Insert, at: usize, text: &Rope) -> u8 {
        let id = self.holder(Char { insert, at }).expect("a named char is in a fragment");
        let f = self.seq.get(id);
        let offset = self.seq.offset(id);

        if f.visible {
            return text.byte(offset[0] + at - f.start);
        }

        self.hidden.byte(offset[1] + at - f.start)
    }

    // A char boundary as `str::is_char_boundary` has it: the end of the text, or a byte that does
    // not continue a char. A continuation byte is 10xxxxxx: https://www.rfc-editor.org/rfc/rfc3629#section-3
    pub(crate) fn is_boundary(&self, insert: Insert, at: usize, text: &Rope) -> bool {
        let len = self.len_of(insert);

        at == len || (at < len && self.byte(insert, at, text) & 0xc0 != 0x80)
    }

    pub(crate) fn pieces(&self, text: &Rope) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut at = self.seq.first();

        while let Some(id) = at {
            let f = self.seq.get(id);
            let offset = self.seq.offset(id);
            let shown = match f.visible {
                true => text.slice(offset[0]..offset[0] + f.len).to_string(),
                false => self.hidden.slice(offset[1]..offset[1] + f.len).to_string(),
            };

            pieces.push(Piece {
                id,
                insert: f.insert,
                start: f.start,
                len: f.len,
                deletes: f.deletes.clone(),
                visible: f.visible,
                text: shown,
            });
            at = self.seq.next(id);
        }

        pieces
    }

    pub(crate) fn shape(&self) -> (usize, Vec<Shape>) {
        self.seq.shape()
    }

    pub(crate) fn index(&self) -> Vec<(Insert, usize, ItemId)> {
        self.by_char.iter().map(|(&(insert, start), &id)| (insert, start, id)).collect()
    }

    pub(crate) fn hidden(&self) -> String {
        self.hidden.to_string()
    }

    pub(crate) fn is_out(&self, version: u64) -> bool {
        self.out.contains(&version)
    }

    pub(crate) fn len_of(&self, insert: Insert) -> usize {
        match self.by_char.range(..=(insert, usize::MAX)).next_back() {
            Some((&(found, start), &id)) if found == insert => start + self.seq.get(id).len,
            _ => 0,
        }
    }

    pub(crate) fn text_of(&self, insert: Insert, text: &Rope) -> String {
        let mut out = String::new();

        for &id in self.by_char.range((insert, 0)..=(insert, usize::MAX)).map(|(_, id)| id) {
            let f = self.seq.get(id);
            let at = self.seq.offset(id);

            if f.visible {
                out.push_str(&text.slice(at[0]..at[0] + f.len).to_string());
            } else {
                out.push_str(&self.hidden.slice(at[1]..at[1] + f.len).to_string());
            }
        }

        out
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

    pub(crate) fn map(&self, pos: usize, v: u64, gravity: Gravity) -> usize {
        let out = self.taken_out(v);
        let anchor = self.anchor_then(pos, gravity, |f| shown_at(f, v, &out));

        self.place(anchor)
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

    fn taken_out(&self, upto: u64) -> HashSet<u64> {
        let mut out = HashSet::new();

        for (undo, versions) in self.undos.range(..=upto).rev() {
            if !out.contains(undo) {
                out.extend(versions);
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

    fn delete(&mut self, p: usize, q: usize, version: u64, removed: &str) -> Vec<(Char, usize)> {
        let mut runs = Vec::new();

        if p == q {
            return runs;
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
                runs.push((self.char(id, 0), len));
                at += len;
            }

            at_id = self.seq.next(id);
        }

        runs
    }

    fn insert(&mut self, p: usize, insert: Insert, len: usize) -> Option<Char> {
        if len == 0 {
            return None;
        }

        let at = self.seek(p);
        let after = match self.seq.before(at) {
            Some(id) => Some(self.char(id, self.seq.get(id).len - 1)),
            None => None,
        };
        let id = self.seq.insert_before(at, Fragment { insert, start: 0, len, deletes: Vec::new(), visible: true });

        self.by_char.insert((insert, 0), id);

        after
    }

    fn strike(&mut self, from: Char, len: usize, version: u64) {
        let end = from.at + len;
        let mut at = from.at;

        while at < end {
            let id = self.starting(Char { insert: from.insert, at });

            if self.seq.get(id).len > end - at {
                self.split(id, end - at);
            }

            self.seq.update(id, |f| f.deletes.push(version));
            at += self.seq.get(id).len;
        }
    }

    fn integrate(&mut self, insert: Insert, after: Option<Char>, text: &str, ids: &[OpId]) {
        if text.is_empty() {
            return;
        }

        let rank = |insert: Insert| (ids[insert.0 as usize], insert.1);
        let mut at = match after {
            Some(c) => self.past(c),
            None => self.seq.first(),
        };

        while let Some(id) = at {
            if rank(self.seq.get(id).insert) < rank(insert) {
                break;
            }

            at = self.seq.next(id);
        }

        let fragment = Fragment { insert, start: 0, len: text.len(), deletes: Vec::new(), visible: false };
        let id = self.seq.insert_before(at, fragment);

        self.by_char.insert((insert, 0), id);
        self.hidden.insert(self.seq.offset(id)[1], text);
    }

    fn starting(&mut self, c: Char) -> ItemId {
        let id = self.holder(c).expect("a named char is in a fragment");
        let k = c.at - self.seq.get(id).start;

        if k == 0 {
            return id;
        }

        self.split(id, k)
    }

    fn past(&mut self, c: Char) -> Option<ItemId> {
        let id = self.holder(c).expect("a named char is in a fragment");
        let f = self.seq.get(id);
        let k = c.at - f.start + 1;

        if k < f.len {
            return Some(self.split(id, k));
        }

        self.seq.next(id)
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

    pub(crate) fn refresh(&mut self, runs: &[(Char, usize)], text: &Rope) -> Vec<Splice> {
        let mut ids = Vec::new();

        for &(from, len) in runs {
            for (_, &id) in self.by_char.range((from.insert, from.at)..(from.insert, from.at + len)) {
                ids.push(id);
            }
        }

        ids.sort_by_cached_key(|&id| self.seq.offset(id)[2]);
        ids.dedup();

        let mut changes: Vec<(usize, usize, String)> = Vec::new();
        let mut grown: isize = 0;

        for id in ids {
            let f = self.seq.get(id);
            let (visible, len, shows) = (f.visible, f.len, self.shows(f));

            if visible == shows {
                continue;
            }

            let old = self.seq.offset(id)[0].strict_sub_signed(grown);

            if changes.last().is_none_or(|c| c.1 != old) {
                changes.push((old, old, String::new()));
            }

            if visible {
                self.hide(id, &text.slice(old..old + len).to_string());
                changes.last_mut().expect("just pushed or touching").1 += len;
                grown -= len as isize;
            } else {
                let shown = self.show(id);

                changes.last_mut().expect("just pushed or touching").2.push_str(&shown);
                grown += len as isize;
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
