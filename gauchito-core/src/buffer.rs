use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::fragments::{Anchor, Char, Cut, Fragments};
use crate::log::{Entry, Log};
use crate::marks::{Data, MarkId, Marks, Namespace, Read, Spec};
use crate::ops::{self, Did, Name, Op, OpId, Pin};
use crate::splice::{Edit, Gravity, Splice};
use crate::undo::Undo;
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

type Coming<'a> = HashMap<OpId, (u64, &'a [ops::Cut])>;

struct Local<'a> {
    id: OpId,
    entry: Entry,
    texts: Vec<&'a str>,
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
    fragments: Fragments,
    pub(crate) marks: Marks,
    log: Log,
    undo: Undo,
}

pub fn is_batch(splices: &[Splice]) -> bool {
    let mut sorted: Vec<&Splice> = splices.iter().collect();

    sorted.sort_by_key(|s| (s.p(), s.q()));

    sorted.windows(2).all(|pair| pair[0].q() <= pair[1].p())
}

impl Buffer {
    pub fn new() -> Self {
        Buffer {
            id: BufferId::next(),
            fragments: Fragments::new(),
            marks: Marks::default(),
            log: Log::new(),
            undo: Undo::default(),
        }
    }

    pub fn from_utf8(bytes: &[u8]) -> anyhow::Result<Self> {
        Ok(Buffer::from_rope(text_from_utf8(bytes)?))
    }

    pub fn from_rope(text: Rope) -> Self {
        let mut buf = Buffer::new();

        if text.len() > 0 {
            let whole = Cut { after: None, removed: Vec::new() };
            let version = buf.log.admit(buf.log.stamp(), Entry::Edit(vec![whole]));

            buf.fragments.seed(version, text);
        }

        buf
    }

    pub fn text(&self) -> &Rope {
        self.fragments.text()
    }

    pub fn version(&self) -> u64 {
        self.log.version()
    }

    pub fn apply(&mut self, batch: &[Splice]) -> Option<(u64, Vec<Edit>)> {
        assert!(is_batch(batch), "the splices of a batch don't overlap");

        let mut cuts = Vec::new();
        let mut texts = Vec::new();

        for splice in from_the_right(batch) {
            cuts.push(self.fragments.name(splice));
            texts.push(splice.text());
        }

        if cuts.is_empty() {
            return None;
        }

        let touched = self.take(Local { id: self.log.stamp(), entry: Entry::Edit(cuts), texts });

        Some((self.log.version(), self.settle(&touched)))
    }

    pub fn undo(&mut self, versions: &[u64]) -> Option<(u64, Vec<Edit>)> {
        let mut versions = versions.to_vec();

        versions.retain(|&v| self.log.has(v));

        if versions.is_empty() {
            return None;
        }

        let touched = self.take(Local { id: self.log.stamp(), entry: Entry::Undo(versions), texts: Vec::new() });

        Some((self.log.version(), self.settle(&touched)))
    }

    pub fn ops(&self, since: Option<u64>) -> Vec<u8> {
        self.encode(self.log.since(since.unwrap_or(0)))
    }

    pub fn vector(&self) -> String {
        self.log.seen().to_string()
    }

    pub fn ops_past(&self, vector: &str) -> Result<Vec<u8>, Refused> {
        let theirs: Vector = vector.parse().map_err(|_| Refused::Malformed)?;

        Ok(self.encode(self.log.past(&theirs)))
    }

    pub fn merge(&mut self, bytes: &[u8]) -> Result<(Vec<u64>, Vec<Edit>), Refused> {
        let ops = ops::decode(bytes).ok_or(Refused::Malformed)?;
        let mut versions = Vec::new();
        let mut touched = Vec::new();

        for op in self.resolve(&ops)? {
            touched.extend(self.take(op));
            versions.push(self.log.version());
        }

        Ok((versions, self.settle(&touched)))
    }

    pub fn op_of(&self, v: u64) -> Option<String> {
        if !self.log.has(v) {
            return None;
        }

        Some(self.op_text(v))
    }

    pub fn batch_of(&self, op: &str) -> Result<u64, Refused> {
        let id = ops::id_from(op).ok_or(Refused::Malformed)?;

        self.log.version_of(id).ok_or(Refused::OutOfOrder)
    }

    pub fn pin(&self, pos: usize, gravity: Gravity) -> String {
        self.anchor_text(self.fragments.anchor(pos, gravity))
    }

    pub fn dump(&self) -> Dump {
        let mut pieces = Vec::new();
        let mut batches = Vec::new();
        let mut marks = Vec::new();

        for piece in self.fragments.pieces() {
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

        for v in self.log.since(0) {
            let mut cuts = Vec::new();
            let mut undoes = Vec::new();

            match self.log.entry(v) {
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

            batches.push(Batch { version: v, op: self.op_text(v), cuts, undoes, out: self.undo.is_out(v) });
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
            text: self.fragments.text_of((v, i)),
        }
    }

    fn op_text(&self, v: u64) -> String {
        ops::id_text(self.log.id(v))
    }

    fn anchor_text(&self, anchor: Anchor) -> String {
        let pin = match anchor {
            Anchor::Start => Pin::Start,
            Anchor::End => Pin::End,
            Anchor::After(c) => Pin::After(self.log.name(c)),
            Anchor::Before(c) => Pin::Before(self.log.name(c)),
        };

        ops::pin_text(pin)
    }

    pub fn place(&self, pin: &str) -> Result<usize, Refused> {
        let nothing = HashMap::new();
        let anchor = match ops::pin_from(pin).ok_or(Refused::Malformed)? {
            Pin::Start => Anchor::Start,
            Pin::End => Anchor::End,
            Pin::After(name) => Anchor::After(self.char(name, 1, &nothing)?),
            Pin::Before(name) => Anchor::Before(self.char(name, 0, &nothing)?),
        };

        Ok(self.fragments.place(anchor))
    }

    pub fn map(&self, pos: usize, v: u64, gravity: Gravity) -> usize {
        self.fragments.map(pos, v, gravity, &self.undo.out_at(&self.log, v))
    }

    pub fn replace(&mut self, bytes: &[u8]) -> anyhow::Result<Option<(u64, Vec<Edit>)>> {
        let new = utf8(bytes)?;
        let old = self.text().to_string();

        Ok(self.apply(&crate::diff::splices(&old, new)))
    }

    pub fn mark(&mut self, ns: &Namespace, specs: Vec<Spec>) -> Vec<MarkId> {
        self.marks.mark(&self.fragments, ns, specs)
    }

    pub fn unmark(&mut self, ns: &Namespace, ids: &[MarkId]) -> Result<(), MarkId> {
        self.marks.unmark(ns, ids)
    }

    pub fn marks(&self, ns: &Namespace, ids: &[MarkId]) -> Result<Vec<Read>, MarkId> {
        self.marks.marks(&self.fragments, ns, ids)
    }

    pub fn clear(&mut self, ns: &Namespace) {
        self.marks.clear(ns);
    }

    pub fn marks_in(&mut self, ns: &Namespace, from: usize, to: usize) -> Vec<Read> {
        self.marks.marks_in(&self.fragments, ns, from, to)
    }

    pub fn ends(&self, ns: &Namespace, id: MarkId) -> (usize, usize) {
        self.marks.ends(&self.fragments, ns, id)
    }

    fn encode(&self, versions: impl IntoIterator<Item = u64>) -> Vec<u8> {
        let mut ops = Vec::new();

        for v in versions {
            ops.push(self.op(v));
        }

        ops::encode(&ops)
    }

    fn op(&self, v: u64) -> Op {
        let did = match self.log.entry(v) {
            Entry::Edit(cuts) => {
                let mut named = Vec::new();

                for (i, cut) in cuts.iter().enumerate() {
                    let mut removed = Vec::new();

                    for &(from, len) in &cut.removed {
                        removed.push((self.log.name(from), len));
                    }

                    let after = cut.after.map(|c| self.log.name(c));
                    let text = self.fragments.text_of((v, i));

                    named.push(ops::Cut { after, removed, text });
                }

                Did::Edit(named)
            }
            Entry::Undo(versions) => {
                let mut ids = Vec::new();

                for &undone in versions {
                    ids.push(self.log.id(undone));
                }

                Did::Undo(ids)
            }
        };

        Op { id: self.log.id(v), seq: self.log.seq(v), did }
    }

    // Parse, don't validate: checking a message answers its ops as this replica takes them, every
    // name turned into the char it stands for, so nothing after it looks a name up again or has to
    // trust one (King, 2019: https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/).
    // A name may point into an op earlier in the same message, which has no version yet: it gets
    // the one it is about to have, since the ops are taken in this order.
    fn resolve<'a>(&self, ops: &'a [Op]) -> Result<Vec<Local<'a>>, Refused> {
        let mut coming: Coming = HashMap::new();
        let mut seen = self.log.seen().clone();
        let mut new = Vec::new();

        for op in ops {
            if self.log.version_of(op.id).is_some() || coming.contains_key(&op.id) {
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

            let version = self.log.version() + 1 + new.len() as u64;
            let mut texts = Vec::new();
            let entry = match &op.did {
                Did::Edit(cuts) => {
                    let mut made = Vec::new();

                    for cut in cuts {
                        let mut removed = Vec::new();
                        let after = match cut.after {
                            Some(name) => Some(self.char(name, 1, &coming)?),
                            None => None,
                        };

                        for &(from, len) in &cut.removed {
                            self.char(from, len, &coming)?;
                            removed.push((self.char(from, 0, &coming)?, len));
                        }

                        made.push(Cut { after, removed });
                        texts.push(cut.text.as_str());
                    }

                    coming.insert(op.id, (version, cuts));

                    Entry::Edit(made)
                }
                Did::Undo(ids) => {
                    let mut versions = Vec::new();

                    for id in ids {
                        let here = self.log.version_of(*id);
                        let ahead = coming.get(id).map(|&(v, _)| v);

                        versions.push(here.or(ahead).ok_or(Refused::OutOfOrder)?);
                    }

                    coming.insert(op.id, (version, &[]));

                    Entry::Undo(versions)
                }
            };

            new.push(Local { id: op.id, entry, texts });
        }

        Ok(new)
    }

    fn char(&self, name: Name, past: usize, coming: &Coming) -> Result<Char, Refused> {
        let at = name.at.saturating_add(past);
        let (version, fits) = match (self.log.version_of(name.op), coming.get(&name.op)) {
            (Some(v), _) => {
                let insert = (v, name.cut);

                (v, name.at < self.fragments.len_of(insert) && self.fragments.is_boundary(insert, at))
            }
            (None, Some(&(v, cuts))) => {
                let text = cuts.get(name.cut).map_or("", |cut| cut.text.as_str());

                (v, name.at < text.len() && text.is_char_boundary(at))
            }
            (None, None) => return Err(Refused::OutOfOrder),
        };

        if !fits {
            return Err(Refused::Malformed);
        }

        Ok(Char { insert: (version, name.cut), at: name.at })
    }

    fn settle(&mut self, versions: &[u64]) -> Vec<Edit> {
        let mut runs = Vec::new();

        for &v in versions {
            for (i, cut) in self.log.cuts(v).iter().enumerate() {
                runs.push((Char { insert: (v, i), at: 0 }, self.fragments.len_of((v, i))));
                runs.extend(&cut.removed);
            }
        }

        self.fragments.refresh(&runs, self.undo.out())
    }

    fn take(&mut self, op: Local) -> Vec<u64> {
        let version = self.log.admit(op.id, op.entry);
        let log = &self.log;

        match log.entry(version) {
            Entry::Edit(cuts) => {
                self.fragments.receive(version, cuts, &op.texts, |v| log.id(v));

                vec![version]
            }
            Entry::Undo(_) => self.undo.record(log, version),
        }
    }
}

// The cuts of a batch are numbered from the right, and of two at one place the later in the batch
// comes first. A text goes to the left of one with a lower number put in after the same byte (see
// `Fragments::integrate`), so texts put in at one place land in the order the batch lists them.
fn from_the_right(batch: &[Splice]) -> Vec<&Splice> {
    let mut order: Vec<&Splice> = batch.iter().rev().filter(|splice| !splice.is_identity()).collect();

    order.sort_by_key(|splice| std::cmp::Reverse((splice.p(), splice.q())));

    order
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
