use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ropey::{Rope, RopeSlice};

use crate::seq::{ItemId, Seq, Shape, Width};
use crate::splice::{Edit, Gravity, Splice};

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

// The text as a sequence CRDT keeps it: every byte ever put in stays, in document order, cut into
// fragments of one insert each (https://zed.dev/blog/crdts). A fragment's bytes sit in `visible` or
// in `hidden`, and the tree says where in either: the two ropes of Zed's `text` crate,
// https://github.com/zed-industries/zed/blob/main/crates/text/src/text.rs
pub(crate) struct Fragments {
    seq: Seq<Fragment>,
    by_char: BTreeMap<(Insert, usize), ItemId>,
    visible: Rope,
    hidden: Rope,
    undos: BTreeMap<u64, Vec<u64>>,
    undoers: HashMap<u64, Vec<u64>>,
    out: HashSet<u64>,
}

impl Fragments {
    pub(crate) fn new() -> Self {
        Fragments {
            seq: Seq::new(),
            by_char: BTreeMap::new(),
            visible: Rope::new(),
            hidden: Rope::new(),
            undos: BTreeMap::new(),
            undoers: HashMap::new(),
            out: HashSet::new(),
        }
    }

    // The text a buffer starts with is the one fragment born shown: its rope comes in whole, at the
    // cost of a pointer, where any other text an op brings is copied in through the hidden rope.
    pub(crate) fn seed(&mut self, version: u64, text: Rope) {
        let whole = Fragment { insert: (version, 0), start: 0, len: text.len(), deletes: Vec::new(), visible: true };
        let id = self.seq.insert_before(None, whole);

        self.by_char.insert(((version, 0), 0), id);
        self.visible = text;
    }

    pub(crate) fn text(&self) -> &Rope {
        &self.visible
    }

    // An op has two phases: it is prepared at its source, which reads and changes nothing, and it
    // takes effect at every replica, the source included (Shapiro, Preguiça, Baquero and Zawirski,
    // "A comprehensive study of Convergent and Commutative Replicated Data Types", 2011:
    // https://inria.hal.science/inria-00555588). This is the first: a splice says positions of the
    // text as it is, and its cut names the bytes it removes and the byte its text goes after, which
    // are the same bytes in every replica.
    pub(crate) fn name(&self, splice: &Splice) -> Cut {
        let mut removed = Vec::new();
        let mut left = splice.q() - splice.p();
        let mut at = match left {
            0 => None,
            _ => self.seq.find(splice.p()),
        };

        while left > 0 {
            let (id, k) = at.expect("a cut ends inside the text");
            let f = self.seq.get(id);

            if f.visible {
                let len = (f.len - k).min(left);

                removed.push((self.char(id, k), len));
                left -= len;
            }

            at = self.seq.next(id).map(|next| (next, 0));
        }

        if splice.text().is_empty() {
            return Cut { after: None, removed };
        }

        Cut { after: self.before(splice.q()), removed }
    }

    // The second phase, the same for an op made here and one that came from another replica.
    pub(crate) fn receive<R: Ord>(&mut self, version: u64, cuts: &[Cut], texts: &[&str], rank: impl Fn(u64) -> R) {
        for (i, cut) in cuts.iter().enumerate() {
            for &(from, len) in &cut.removed {
                self.strike(from, len, version);
            }

            self.integrate((version, i), cut.after, texts[i], &rank);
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

    pub(crate) fn byte(&self, insert: Insert, at: usize) -> u8 {
        let id = self.holder(Char { insert, at }).expect("a named char is in a fragment");

        self.bytes(id).byte(at - self.seq.get(id).start)
    }

    // A char boundary as `str::is_char_boundary` has it: the end of the text, or a byte that does
    // not continue a char. A continuation byte is 10xxxxxx: https://www.rfc-editor.org/rfc/rfc3629#section-3
    pub(crate) fn is_boundary(&self, insert: Insert, at: usize) -> bool {
        let len = self.len_of(insert);

        at == len || (at < len && self.byte(insert, at) & 0xc0 != 0x80)
    }

    pub(crate) fn pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut at = self.seq.first();

        while let Some(id) = at {
            let f = self.seq.get(id);

            pieces.push(Piece {
                id,
                insert: f.insert,
                start: f.start,
                len: f.len,
                deletes: f.deletes.clone(),
                visible: f.visible,
                text: self.bytes(id).to_string(),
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

    pub(crate) fn text_of(&self, insert: Insert) -> String {
        let mut out = String::new();

        for &id in self.by_char.range((insert, 0)..=(insert, usize::MAX)).map(|(_, id)| id) {
            out.push_str(&self.bytes(id).to_string());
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

    fn before(&self, pos: usize) -> Option<Char> {
        let at = match self.seq.find(pos) {
            Some((id, k)) if k > 0 => return Some(self.char(id, k - 1)),
            Some((id, _)) => Some(id),
            None => None,
        };
        let id = self.seq.before(at)?;

        Some(self.char(id, self.seq.get(id).len - 1))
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

    // Where a text goes among others put in after the same byte: past every one of a higher rank,
    // so every replica lands on the same order whatever order the ops came in. It is the rule of RGA
    // (Roh, Jeon, Kim and Lee, "Replicated abstract data types: Building blocks for collaborative
    // applications", 2011: https://doi.org/10.1016/j.jpdc.2010.12.006).
    // The slow part of a key: the text is born hidden, like any text an op brings, and `refresh`
    // moves it to the shown rope. A key so crosses the hidden rope, where once it went straight in.
    fn integrate<R: Ord>(&mut self, insert: Insert, after: Option<Char>, text: &str, rank: &impl Fn(u64) -> R) {
        if text.is_empty() {
            return;
        }

        let rank = |insert: Insert| (rank(insert.0), insert.1);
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

    fn bytes(&self, id: ItemId) -> RopeSlice<'_> {
        let f = self.seq.get(id);
        let at = self.seq.offset(id);

        if f.visible {
            return self.visible.slice(at[0]..at[0] + f.len);
        }

        self.hidden.slice(at[1]..at[1] + f.len)
    }

    fn hide(&mut self, id: ItemId, at: usize, text: &str) {
        self.hidden.insert(at, text);
        self.seq.update(id, |f| f.visible = false);
    }

    fn show(&mut self, id: ItemId, at: usize, shown: &mut String) {
        let len = self.seq.get(id).len;

        shown.extend(self.hidden.slice(at..at + len).chunks());
        self.hidden.remove(at..at + len);
        self.seq.update(id, |f| f.visible = true);
    }

    pub(crate) fn refresh(&mut self, runs: &[(Char, usize)]) -> Vec<Edit> {
        let mut ids = Vec::new();

        for &(from, len) in runs {
            for (_, &id) in self.by_char.range((from.insert, from.at)..(from.insert, from.at + len)) {
                ids.push(id);
            }
        }

        ids.sort_by_cached_key(|&id| self.seq.offset(id)[2]);
        ids.dedup();

        let mut edits: Vec<Edit> = Vec::new();
        let mut shown = String::new();

        // The slow part: every fragment that hides or shows is one edit of the hidden rope. The
        // shown rope is edited once for each run of fragments that touch, when the run ends: until
        // then the bytes the run still has to hide sit right after the ones it already took.
        for id in ids {
            let f = self.seq.get(id);
            let (visible, len, shows) = (f.visible, f.len, self.shows(f));

            if visible == shows {
                continue;
            }

            let at = self.seq.offset(id);

            if edits.last().is_none_or(|edit| edit.new_to != at[0]) {
                self.settle(edits.last(), &shown);
                shown.clear();
                edits.push(Edit { from: at[0], removed: String::new(), new_to: at[0] });
            }

            let edit = edits.last_mut().expect("just pushed or touching");

            if visible {
                let taken = edit.removed.len();
                let old = edit.from + taken;

                edit.removed.extend(self.visible.slice(old..old + len).chunks());
                self.hide(id, at[1], &edit.removed[taken..]);
            } else {
                self.show(id, at[1], &mut shown);
                edit.new_to += len;
            }
        }

        self.settle(edits.last(), &shown);

        edits
    }

    fn settle(&mut self, edit: Option<&Edit>, shown: &str) {
        let Some(edit) = edit else { return };

        // An empty edit of a rope still walks down it.
        if !edit.removed.is_empty() {
            self.visible.remove(edit.from..edit.from + edit.removed.len());
        }

        if !shown.is_empty() {
            self.visible.insert(edit.from, shown);
        }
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
