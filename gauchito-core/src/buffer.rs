use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::fragments::{Anchor, Char, Cut, Fragments};
use crate::marks::{Data, MarkId, Marks, Namespace, Read, Spec};
use crate::ops::{self, Did, Name, Op, OpId, Pin};
use crate::splice::{Edit, Gravity, Splice};
use crate::vector::Vector;

static NEXT_BUFFER_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub usize);

impl BufferId {
    pub fn next() -> Self {
        BufferId(NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Malformed,
    OutOfOrder,
}

enum Entry {
    Edit(Vec<Cut>),
    Undo(Vec<u64>),
}

pub struct Piece {
    pub id: usize,
    pub op: String,
    pub part: usize,
    pub start: usize,
    pub len: usize,
    pub visible: bool,
    pub deletes: Vec<String>,
    pub text: String,
}

pub struct Said {
    pub after: Option<String>,
    pub removed: Vec<(String, usize)>,
    pub text: String,
}

pub struct Batch {
    pub version: u64,
    pub op: String,
    pub cuts: Vec<Said>,
    pub undoes: Vec<String>,
    pub out: bool,
}

pub struct Held {
    pub from: String,
    pub to: String,
    pub data: Option<Rc<Data>>,
}

pub struct Node {
    pub parent: Option<usize>,
    pub width: [usize; 3],
    pub leaf: bool,
    pub holds: Vec<usize>,
}

pub struct Indexed {
    pub op: String,
    pub part: usize,
    pub start: usize,
    pub id: usize,
}

pub struct Dump {
    pub pieces: Vec<Piece>,
    pub batches: Vec<Batch>,
    pub marks: Vec<Held>,
    pub root: usize,
    pub nodes: Vec<Node>,
    pub index: Vec<Indexed>,
    pub hidden: String,
}

pub struct Buffer {
    pub id: BufferId,
    text: Rope,
    version: u64,
    fragments: Fragments,
    pub(crate) marks: Marks,
    replica: u64,
    clock: u64,
    first: u64,
    ids: Vec<OpId>,
    seqs: Vec<u64>,
    seen: Vector,
    known: HashMap<OpId, u64>,
    log: Vec<Entry>,
}

pub fn is_batch(splices: &[Splice]) -> bool {
    let mut sorted: Vec<&Splice> = splices.iter().collect();

    sorted.sort_by_key(|s| (s.p(), s.q()));

    sorted.windows(2).all(|pair| pair[0].q() <= pair[1].p())
}

fn ordered(batch: &[Splice]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..batch.len()).rev().collect();

    order.sort_by_key(|&i| std::cmp::Reverse((batch[i].p(), batch[i].q())));

    order
}

impl Buffer {
    pub fn new() -> Self {
        Buffer::from_rope(Rope::new())
    }

    pub fn from_utf8(bytes: &[u8]) -> anyhow::Result<Self> {
        Ok(Buffer::from_rope(text_from_utf8(bytes)?))
    }

    pub fn from_rope(text: Rope) -> Self {
        let replica = ops::replica();
        let base = OpId { lamport: 0, replica };
        let whole = Cut { after: None, removed: Vec::new() };
        let mut seen = Vector::default();
        let mut known = HashMap::new();
        let mut first = 1;

        if text.len() > 0 {
            seen.add(replica);
            known.insert(base, 0);
            first = 0;
        }

        Buffer {
            id: BufferId::next(),
            fragments: Fragments::new(text.len()),
            text,
            version: 0,
            marks: Marks::default(),
            replica,
            clock: 0,
            first,
            ids: vec![base],
            seqs: vec![0],
            seen,
            known,
            log: vec![Entry::Edit(vec![whole])],
        }
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn apply(&mut self, batch: &[Splice]) -> Option<(u64, Vec<Edit>)> {
        assert!(is_batch(batch), "the splices of a batch don't overlap");

        if batch.is_empty() {
            return None;
        }

        let cuts = self.cut(batch);
        let version = self.admit(self.stamp());
        let made = self.fragments.edit(version, &cuts);

        self.log.push(Entry::Edit(made));

        Some((version, edits(cuts)))
    }

    pub fn undo(&mut self, versions: &[u64]) -> Option<(u64, Vec<Edit>)> {
        let mut versions = versions.to_vec();

        versions.retain(|&v| v >= self.first);

        if versions.is_empty() {
            return None;
        }

        let version = self.admit(self.stamp());
        let flipped = self.fragments.undone(version, versions.clone());
        let batch = self.fragments.refresh(&self.runs(&flipped), &self.text);
        let cuts = self.cut(&batch);

        self.log.push(Entry::Undo(versions));

        Some((version, edits(cuts)))
    }

    pub fn ops(&self, since: Option<u64>) -> Vec<u8> {
        let first = match since {
            Some(v) => self.first.max(v + 1),
            None => self.first,
        };
        let mut ops = Vec::new();

        for v in first..=self.version {
            ops.push(self.op(v));
        }

        ops::encode(&ops)
    }

    pub fn vector(&self) -> String {
        self.seen.to_string()
    }

    pub fn ops_past(&self, vector: &str) -> Result<Vec<u8>, Refused> {
        let theirs: Vector = vector.parse().map_err(|_| Refused::Malformed)?;
        let mut ops = Vec::new();

        for v in self.first..=self.version {
            let i = v as usize;

            if self.seqs[i] >= theirs.count(self.ids[i].replica) {
                ops.push(self.op(v));
            }
        }

        Ok(ops::encode(&ops))
    }

    pub fn merge(&mut self, bytes: &[u8]) -> Result<(Vec<u64>, Vec<Edit>), Refused> {
        let ops = ops::decode(bytes).ok_or(Refused::Malformed)?;
        let new = self.new_among(ops)?;
        let mut versions = Vec::new();
        let mut touched = Vec::new();

        for op in new {
            touched.extend(self.take(op));
            versions.push(self.version);
        }

        let batch = self.fragments.refresh(&self.runs(&touched), &self.text);
        let cuts = self.cut(&batch);

        Ok((versions, edits(cuts)))
    }

    pub fn op_of(&self, v: u64) -> Option<String> {
        if v < self.first {
            return None;
        }

        Some(ops::id_text(self.ids[v as usize]))
    }

    pub fn batch_of(&self, op: &str) -> Result<u64, Refused> {
        let id = ops::id_from(op).ok_or(Refused::Malformed)?;

        self.known.get(&id).copied().ok_or(Refused::OutOfOrder)
    }

    pub fn pin(&self, pos: usize, gravity: Gravity) -> String {
        self.anchor_text(self.fragments.anchor(pos, gravity))
    }

    pub fn dump(&self) -> Dump {
        let mut pieces = Vec::new();
        let mut batches = Vec::new();
        let mut marks = Vec::new();

        for piece in self.fragments.pieces(&self.text) {
            pieces.push(Piece {
                id: piece.id,
                op: self.op_text(piece.insert.0),
                part: piece.insert.1,
                start: piece.start,
                len: piece.len,
                visible: piece.visible,
                deletes: piece.deletes.iter().map(|&v| self.op_text(v)).collect(),
                text: piece.text,
            });
        }

        for v in self.first..=self.version {
            let mut cuts = Vec::new();
            let mut undoes = Vec::new();

            match &self.log[v as usize] {
                Entry::Edit(made) => {
                    for (i, cut) in made.iter().enumerate() {
                        cuts.push(self.said(v, i, cut));
                    }
                }
                Entry::Undo(versions) => {
                    for &undone in versions {
                        undoes.push(self.op_text(undone));
                    }
                }
            }

            batches.push(Batch { version: v, op: self.op_text(v), cuts, undoes, out: self.fragments.is_out(v) });
        }

        for (from, to, data) in self.marks.anchors() {
            marks.push(Held { from: self.anchor_text(from), to: self.anchor_text(to), data });
        }

        let (root, shapes) = self.fragments.shape();
        let mut nodes = Vec::new();
        let mut index = Vec::new();

        for shape in shapes {
            nodes.push(Node { parent: shape.parent, width: shape.width, leaf: shape.leaf, holds: shape.holds });
        }

        for (insert, start, id) in self.fragments.index() {
            index.push(Indexed { op: self.op_text(insert.0), part: insert.1, start, id });
        }

        Dump { pieces, batches, marks, root, nodes, index, hidden: self.fragments.hidden() }
    }

    fn said(&self, v: u64, i: usize, cut: &Cut) -> Said {
        let mut removed = Vec::new();

        for &(from, len) in &cut.removed {
            removed.push((self.anchor_text(Anchor::Before(from)), len));
        }

        Said {
            after: cut.after.map(|c| self.anchor_text(Anchor::After(c))),
            removed,
            text: self.fragments.text_of((v, i), &self.text),
        }
    }

    fn op_text(&self, v: u64) -> String {
        ops::id_text(self.ids[v as usize])
    }

    fn anchor_text(&self, anchor: Anchor) -> String {
        let pin = match anchor {
            Anchor::Start => Pin::Start,
            Anchor::End => Pin::End,
            Anchor::After(c) => Pin::After(self.name(c)),
            Anchor::Before(c) => Pin::Before(self.name(c)),
        };

        ops::pin_text(pin)
    }

    pub fn place(&self, pin: &str) -> Result<usize, Refused> {
        let nothing = HashMap::new();
        let anchor = match ops::pin_from(pin).ok_or(Refused::Malformed)? {
            Pin::Start => Anchor::Start,
            Pin::End => Anchor::End,
            Pin::After(name) => {
                self.boundary(name, 1, &nothing)?;

                Anchor::After(self.char(name))
            }
            Pin::Before(name) => {
                self.boundary(name, 0, &nothing)?;
                self.boundary(name, 1, &nothing)?;

                Anchor::Before(self.char(name))
            }
        };

        Ok(self.fragments.place(anchor))
    }

    pub fn map(&self, pos: usize, v: u64, gravity: Gravity) -> usize {
        self.fragments.map(pos, v, gravity)
    }

    pub fn replace(&mut self, bytes: &[u8]) -> anyhow::Result<Option<(u64, Vec<Edit>)>> {
        let new = utf8(bytes)?;
        let old = self.text.to_string();

        Ok(self.apply(&crate::diff::splices(&old, new)))
    }

    pub fn mark(&mut self, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.marks.mark(&self.fragments, ns, specs)
    }

    pub fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.marks.unmark(ns, ids)
    }

    pub fn marks(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read>, MarkId> {
        self.marks.marks(&self.fragments, ns, ids)
    }

    pub fn clear(&mut self, ns: &Namespace) {
        self.marks.clear(ns);
    }

    pub fn marks_in(&mut self, ns: &Namespace, from: usize, to: usize) -> Vec<Read> {
        self.marks.marks_in(&self.fragments, ns, from, to)
    }

    pub fn ends(&self, id: MarkId) -> (usize, usize) {
        self.marks.ends(&self.fragments, id)
    }

    fn stamp(&self) -> OpId {
        OpId { lamport: self.clock + 1, replica: self.replica }
    }

    fn admit(&mut self, id: OpId) -> u64 {
        self.version += 1;
        self.clock = self.clock.max(id.lamport);
        self.ids.push(id);
        self.seqs.push(self.seen.count(id.replica));
        self.seen.add(id.replica);
        self.known.insert(id, self.version);

        self.version
    }

    fn op(&self, v: u64) -> Op {
        let did = match &self.log[v as usize] {
            Entry::Edit(cuts) => {
                let mut named = Vec::new();

                for (i, cut) in cuts.iter().enumerate() {
                    let mut removed = Vec::new();

                    for &(from, len) in &cut.removed {
                        removed.push((self.name(from), len));
                    }

                    let after = cut.after.map(|c| self.name(c));
                    let text = self.fragments.text_of((v, i), &self.text);

                    named.push(ops::Cut { after, removed, text });
                }

                Did::Edit(named)
            }
            Entry::Undo(versions) => {
                let mut ids = Vec::new();

                for &undone in versions {
                    ids.push(self.ids[undone as usize]);
                }

                Did::Undo(ids)
            }
        };

        Op { id: self.ids[v as usize], seq: self.seqs[v as usize], did }
    }

    fn name(&self, c: Char) -> Name {
        Name { op: self.ids[c.insert.0 as usize], cut: c.insert.1, at: c.at }
    }

    fn char(&self, name: Name) -> Char {
        Char { insert: (self.known[&name.op], name.cut), at: name.at }
    }

    fn new_among(&self, ops: Vec<Op>) -> Result<Vec<Op>, Refused> {
        let mut coming: HashMap<OpId, &[ops::Cut]> = HashMap::new();
        let mut seen = self.seen.clone();

        for op in &ops {
            if self.known.contains_key(&op.id) || coming.contains_key(&op.id) {
                continue;
            }

            let next = seen.count(op.id.replica);

            if op.seq > next {
                return Err(Refused::OutOfOrder);
            }

            if op.seq < next {
                return Err(Refused::Malformed);
            }

            seen.add(op.id.replica);

            match &op.did {
                Did::Edit(cuts) => {
                    for cut in cuts {
                        if let Some(after) = cut.after {
                            self.boundary(after, 1, &coming)?;
                        }

                        for &(from, len) in &cut.removed {
                            self.boundary(from, 0, &coming)?;
                            self.boundary(from, len, &coming)?;
                        }
                    }

                    coming.insert(op.id, cuts);
                }
                Did::Undo(ids) => {
                    for id in ids {
                        if !self.known.contains_key(id) && !coming.contains_key(id) {
                            return Err(Refused::OutOfOrder);
                        }
                    }

                    coming.insert(op.id, &[]);
                }
            }
        }

        let mut ids: HashSet<OpId> = coming.into_keys().collect();
        let mut new = Vec::new();

        for op in ops {
            if ids.remove(&op.id) {
                new.push(op);
            }
        }

        Ok(new)
    }

    fn boundary(&self, name: Name, past: usize, coming: &HashMap<OpId, &[ops::Cut]>) -> Result<(), Refused> {
        let version = self.known.get(&name.op);
        let cuts = coming.get(&name.op);
        let whole = match (version, cuts) {
            (Some(&v), _) => self.fragments.len_of((v, name.cut)),
            (None, Some(cuts)) => cuts.get(name.cut).map_or(0, |cut| cut.text.len()),
            (None, None) => return Err(Refused::OutOfOrder),
        };
        let at = name.at.checked_add(past).ok_or(Refused::Malformed)?;

        if at > whole || (past == 0 && at == whole) {
            return Err(Refused::Malformed);
        }

        if at == whole {
            return Ok(());
        }

        let byte = match (version, cuts) {
            (Some(&v), _) => self.fragments.byte((v, name.cut), at, &self.text),
            (None, Some(cuts)) => cuts[name.cut].text.as_bytes()[at],
            (None, None) => unreachable!("an unknown op was refused above"),
        };

        if byte & 0xc0 == 0x80 {
            return Err(Refused::Malformed);
        }

        Ok(())
    }

    fn runs(&self, versions: &[u64]) -> Vec<(Char, usize)> {
        let mut runs = Vec::new();

        for &v in versions {
            let Entry::Edit(cuts) = &self.log[v as usize] else { continue };

            for (i, cut) in cuts.iter().enumerate() {
                runs.push((Char { insert: (v, i), at: 0 }, self.fragments.len_of((v, i))));
                runs.extend(&cut.removed);
            }
        }

        runs
    }

    fn take(&mut self, op: Op) -> Vec<u64> {
        let version = self.admit(op.id);

        match op.did {
            Did::Edit(cuts) => {
                let mut made = Vec::new();
                let mut texts = Vec::new();

                for cut in cuts {
                    let mut removed = Vec::new();

                    for (from, len) in cut.removed {
                        removed.push((self.char(from), len));
                    }

                    made.push(Cut { after: cut.after.map(|name| self.char(name)), removed });
                    texts.push(cut.text);
                }

                self.fragments.receive(version, &made, &texts, &self.ids);
                self.log.push(Entry::Edit(made));

                vec![version]
            }
            Did::Undo(ids) => {
                let mut versions = Vec::new();

                for id in ids {
                    versions.push(self.known[&id]);
                }

                self.log.push(Entry::Undo(versions.clone()));

                self.fragments.undone(version, versions)
            }
        }
    }

    fn cut(&mut self, batch: &[Splice]) -> Vec<(Splice, String)> {
        let mut cuts = Vec::new();

        for i in ordered(batch) {
            let splice = &batch[i];
            let removed = splice.apply(&mut self.text).text().to_string();

            cuts.push((splice.clone(), removed));
        }

        cuts
    }
}

fn edits(cuts: Vec<(Splice, String)>) -> Vec<Edit> {
    let mut edits = Vec::new();
    let mut shift: isize = 0;

    for (splice, removed) in cuts.into_iter().rev() {
        if splice.is_identity() {
            continue;
        }

        let from = splice.p().strict_add_signed(shift);
        let new_to = from + splice.text().len();

        shift += splice.text().len() as isize - removed.len() as isize;
        edits.push(Edit { from, removed, new_to });
    }

    edits
}

pub fn text_from_utf8(bytes: &[u8]) -> anyhow::Result<Rope> {
    Ok(Rope::from_str(utf8(bytes)?))
}

fn utf8(bytes: &[u8]) -> anyhow::Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| anyhow!("not utf-8"))
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "tests/buffer.rs"]
mod tests;
