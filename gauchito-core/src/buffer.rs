use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::fragments::{Anchor, Byte, Cut, Fragments, Insert, Run};
use crate::log::{Did, Log};
use crate::ops::{self, Op, OpId};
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

type Coming<'a> = HashMap<OpId, (u64, &'a [String])>;

// An op as this replica takes it: what it did, in this replica's names, and the texts it brings.
struct Local<'a> {
    id: OpId,
    did: Did,
    texts: Vec<&'a str>,
}

pub struct Buffer {
    pub id: BufferId,
    fragments: Fragments,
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
        Buffer { id: BufferId::next(), fragments: Fragments::new(), log: Log::new(), undo: Undo::default() }
    }

    pub fn from_utf8(bytes: &[u8]) -> anyhow::Result<Self> {
        Ok(Buffer::from_rope(text_from_utf8(bytes)?))
    }

    pub fn from_rope(text: Rope) -> Self {
        let mut buf = Buffer::new();

        if text.len() > 0 {
            let whole = Cut { after: None, removed: Vec::new() };
            let version = buf.log.admit(buf.log.stamp(), Did::Edit(vec![whole]));

            buf.fragments.seed(version, text);
        }

        buf
    }

    pub fn text(&self) -> &Rope {
        self.fragments.text()
    }

    pub(crate) fn fragments(&self) -> &Fragments {
        &self.fragments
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

        let touched = self.take(Local { id: self.log.stamp(), did: Did::Edit(cuts), texts });

        Some((self.log.version(), self.settle(&touched)))
    }

    pub fn undo(&mut self, versions: &[u64]) -> Option<(u64, Vec<Edit>)> {
        let mut versions = versions.to_vec();

        versions.retain(|&v| self.log.has(v));

        if versions.is_empty() {
            return None;
        }

        let touched = self.take(Local { id: self.log.stamp(), did: Did::Undo(versions), texts: Vec::new() });

        Some((self.log.version(), self.settle(&touched)))
    }

    pub fn ops(&self, since: Option<u64>) -> Vec<u8> {
        self.encode(self.log.since(since.unwrap_or(0)))
    }

    pub fn vector(&self) -> String {
        self.log.seen().to_string()
    }

    pub fn ops_past(&self, vector: &str) -> Result<Vec<u8>, Refused> {
        let theirs = Vector::parse(vector).ok_or(Refused::Malformed)?;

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

        Some(self.log.id(v).to_string())
    }

    pub fn batch_of(&self, op: &str) -> Result<u64, Refused> {
        let id = OpId::parse(op).ok_or(Refused::Malformed)?;

        self.log.version_of(id).ok_or(Refused::OutOfOrder)
    }

    pub fn pin(&self, pos: usize, gravity: Gravity) -> String {
        self.pin_text(self.fragments.anchor(pos, gravity))
    }

    fn pin_text(&self, anchor: Anchor) -> String {
        anchor.map(|v| self.log.id(v)).to_string()
    }

    pub fn place(&self, pin: &str) -> Result<usize, Refused> {
        let nothing = HashMap::new();
        let anchor = match ops::Anchor::parse(pin).ok_or(Refused::Malformed)? {
            ops::Anchor::Start => Anchor::Start,
            ops::Anchor::End => Anchor::End,
            ops::Anchor::After(name) => Anchor::After(self.byte(name, 1, &nothing)?),
            ops::Anchor::Before(name) => Anchor::Before(self.byte(name, 0, &nothing)?),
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

    fn encode(&self, versions: impl IntoIterator<Item = u64>) -> Vec<u8> {
        let mut ops = Vec::new();

        for v in versions {
            ops.push(self.op(v));
        }

        ops::encode(&ops)
    }

    fn op(&self, v: u64) -> Op {
        let did = self.log.did(v).map(|v| self.log.id(v));
        let mut texts = Vec::new();

        for cut in 0..self.log.cuts(v).len() {
            texts.push(self.fragments.text_of(Insert { op: v, cut }));
        }

        Op { id: self.log.id(v), seq: self.log.seq(v), did, texts }
    }

    // Parse, don't validate: checking a message answers its ops as this replica takes them, every
    // name turned into the byte it stands for, so nothing after it looks a name up again or has to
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
            let did = match &op.did {
                ops::Did::Edit(cuts) => {
                    let mut made = Vec::new();

                    for cut in cuts {
                        let mut removed = Vec::new();
                        let after = match cut.after {
                            Some(name) => Some(self.byte(name, 1, &coming)?),
                            None => None,
                        };

                        for run in &cut.removed {
                            self.byte(run.from, run.len, &coming)?;
                            removed.push(Run { from: self.byte(run.from, 0, &coming)?, len: run.len });
                        }

                        made.push(Cut { after, removed });
                    }

                    Did::Edit(made)
                }
                ops::Did::Undo(ids) => {
                    let mut versions = Vec::new();

                    for id in ids {
                        let here = self.log.version_of(*id);
                        let ahead = coming.get(id).map(|&(v, _)| v);

                        versions.push(here.or(ahead).ok_or(Refused::OutOfOrder)?);
                    }

                    Did::Undo(versions)
                }
            };

            coming.insert(op.id, (version, &op.texts));
            new.push(Local { id: op.id, did, texts: op.texts.iter().map(String::as_str).collect() });
        }

        Ok(new)
    }

    fn byte(&self, name: ops::Byte, past: usize, coming: &Coming) -> Result<Byte, Refused> {
        let cut = name.insert.cut;
        let at = name.at.saturating_add(past);
        let (version, fits) = match (self.log.version_of(name.insert.op), coming.get(&name.insert.op)) {
            (Some(v), _) => {
                let insert = Insert { op: v, cut };

                (v, name.at < self.fragments.len_of(insert) && self.fragments.is_boundary(insert, at))
            }
            (None, Some(&(v, texts))) => {
                let text = texts.get(cut).map_or("", String::as_str);

                (v, name.at < text.len() && text.is_char_boundary(at))
            }
            (None, None) => return Err(Refused::OutOfOrder),
        };

        if !fits {
            return Err(Refused::Malformed);
        }

        Ok(Byte { insert: Insert { op: version, cut }, at: name.at })
    }

    fn settle(&mut self, versions: &[u64]) -> Vec<Edit> {
        let mut runs = Vec::new();

        for &v in versions {
            for (i, cut) in self.log.cuts(v).iter().enumerate() {
                let insert = Insert { op: v, cut: i };

                runs.push(Run { from: Byte { insert, at: 0 }, len: self.fragments.len_of(insert) });
                runs.extend(&cut.removed);
            }
        }

        self.fragments.refresh(&runs, self.undo.out())
    }

    fn take(&mut self, op: Local) -> Vec<u64> {
        let version = self.log.admit(op.id, op.did);
        let log = &self.log;

        match log.did(version) {
            Did::Edit(cuts) => {
                self.fragments.receive(version, cuts, &op.texts, |v| log.id(v));

                vec![version]
            }
            Did::Undo(_) => self.undo.record(log, version),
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
