use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};

use crate::names::{self, Insert, Run};
use crate::wire::{Reader, put, put_all, put_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct OpId {
    pub(crate) lamport: u64,
    pub(crate) replica: u64,
}

// The names as every replica says them, with an op named by its id.
pub(crate) type Byte = names::Byte<OpId>;
pub(crate) type Cut = names::Cut<OpId>;
pub(crate) type Did = names::Did<OpId>;
pub(crate) type Anchor = names::Anchor<OpId>;

// An op as it travels: who made it and where it falls in their own count, what it did, and the text
// of each of its cuts, in their order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Op {
    pub(crate) id: OpId,
    pub(crate) seq: u64,
    pub(crate) did: Did,
    pub(crate) texts: Vec<String>,
}

const EDIT: u64 = 0;
const UNDO: u64 = 1;

pub(crate) fn replica() -> u64 {
    RandomState::new().build_hasher().finish()
}

pub(crate) fn encode(ops: &[Op]) -> Vec<u8> {
    let mut out = Vec::new();

    for op in ops {
        let kind = match op.did {
            Did::Edit(_) => EDIT,
            Did::Undo(_) => UNDO,
        };

        put(&mut out, kind);
        put_id(&mut out, &op.id);
        put(&mut out, op.seq);

        match &op.did {
            Did::Edit(cuts) => put_all(&mut out, cuts.iter().zip(&op.texts), put_cut),
            Did::Undo(ids) => put_all(&mut out, ids.iter(), put_id),
        }
    }

    out
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Vec<Op>> {
    let mut reader = Reader::new(bytes);
    let mut ops = Vec::new();

    while !reader.is_empty() {
        let kind = reader.number()?;
        let id = read_id(&mut reader)?;
        let seq = reader.number()?;
        let (did, texts) = match kind {
            EDIT => {
                let (cuts, texts) = reader.list(read_cut)?.into_iter().unzip();

                (Did::Edit(cuts), texts)
            }
            UNDO => (Did::Undo(reader.list(read_id)?), Vec::new()),
            _ => return None,
        };

        ops.push(Op { id, seq, did, texts });
    }

    Some(ops)
}

// What names an op, a byte or a place outside a buffer is text, and a text is a name only when it
// is exactly what its value prints: `07:1` and `7:+1` name nothing, so equal names are equal text.

impl fmt::Display for OpId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:x}:{}", self.replica, self.lamport)
    }
}

impl OpId {
    pub(crate) fn parse(text: &str) -> Option<OpId> {
        let (replica, lamport) = text.split_once(':')?;
        let id = OpId { lamport: lamport.parse().ok()?, replica: u64::from_str_radix(replica, 16).ok()? };

        (id.to_string() == text).then_some(id)
    }
}

impl fmt::Display for Byte {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}:{}", self.insert.op, self.insert.cut, self.at)
    }
}

impl Byte {
    fn parse(text: &str) -> Option<Byte> {
        let (rest, at) = text.rsplit_once(':')?;
        let (op, cut) = rest.rsplit_once(':')?;

        Some(Byte { insert: Insert { op: OpId::parse(op)?, cut: cut.parse().ok()? }, at: at.parse().ok()? })
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Anchor::Start => write!(f, "start"),
            Anchor::End => write!(f, "end"),
            Anchor::After(byte) => write!(f, "after {byte}"),
            Anchor::Before(byte) => write!(f, "before {byte}"),
        }
    }
}

impl Anchor {
    pub(crate) fn parse(text: &str) -> Option<Anchor> {
        let pin = match text.split_once(' ') {
            Some(("after", byte)) => Anchor::After(Byte::parse(byte)?),
            Some(("before", byte)) => Anchor::Before(Byte::parse(byte)?),
            Some(_) => return None,
            None if text == "start" => Anchor::Start,
            None if text == "end" => Anchor::End,
            None => return None,
        };

        (pin.to_string() == text).then_some(pin)
    }
}

fn put_id(out: &mut Vec<u8>, id: &OpId) {
    put(out, id.lamport);
    put(out, id.replica);
}

fn put_byte(out: &mut Vec<u8>, byte: &Byte) {
    put_id(out, &byte.insert.op);
    put(out, byte.insert.cut as u64);
    put(out, byte.at as u64);
}

fn put_run(out: &mut Vec<u8>, run: &Run<OpId>) {
    put_byte(out, &run.from);
    put(out, run.len as u64);
}

fn put_cut(out: &mut Vec<u8>, (cut, text): (&Cut, &String)) {
    match &cut.after {
        Some(byte) => {
            put(out, 1);
            put_byte(out, byte);
        }
        None => put(out, 0),
    }

    put_all(out, cut.removed.iter(), put_run);
    put_text(out, text);
}

fn read_size(reader: &mut Reader) -> Option<usize> {
    usize::try_from(reader.number()?).ok()
}

fn read_id(reader: &mut Reader) -> Option<OpId> {
    let lamport = reader.number()?;
    let replica = reader.number()?;

    Some(OpId { lamport, replica })
}

fn read_byte(reader: &mut Reader) -> Option<Byte> {
    let op = read_id(reader)?;
    let cut = read_size(reader)?;
    let at = read_size(reader)?;

    Some(Byte { insert: Insert { op, cut }, at })
}

fn read_run(reader: &mut Reader) -> Option<Run<OpId>> {
    let from = read_byte(reader)?;
    let len = read_size(reader)?;

    Some(Run { from, len })
}

fn read_cut(reader: &mut Reader) -> Option<(Cut, String)> {
    let after = match reader.number()? {
        0 => None,
        1 => Some(read_byte(reader)?),
        _ => return None,
    };
    let removed = reader.list(read_run)?;
    let text = reader.text()?;

    Some((Cut { after, removed }, text))
}

#[cfg(test)]
#[path = "tests/ops.rs"]
mod tests;
