use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use crate::names::{self, Insert, Run};
use crate::wire::{Reader, put};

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
        match &op.did {
            Did::Edit(cuts) => {
                put(&mut out, EDIT);
                put_id(&mut out, op.id);
                put(&mut out, op.seq);
                put(&mut out, cuts.len() as u64);

                for (cut, text) in cuts.iter().zip(&op.texts) {
                    put_cut(&mut out, cut, text);
                }
            }
            Did::Undo(ids) => {
                put(&mut out, UNDO);
                put_id(&mut out, op.id);
                put(&mut out, op.seq);
                put(&mut out, ids.len() as u64);

                for &id in ids {
                    put_id(&mut out, id);
                }
            }
        }
    }

    out
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Vec<Op>> {
    let mut reader = Reader::new(bytes);
    let mut ops = Vec::new();

    while !reader.is_empty() {
        let kind = reader.number()?;
        let id = id(&mut reader)?;
        let seq = reader.number()?;
        let count = reader.number()?;
        let (did, texts) = match kind {
            EDIT => {
                let (cuts, texts) = cuts(&mut reader, count)?;

                (Did::Edit(cuts), texts)
            }
            UNDO => (Did::Undo(ids(&mut reader, count)?), Vec::new()),
            _ => return None,
        };

        ops.push(Op { id, seq, did, texts });
    }

    Some(ops)
}

pub(crate) fn pin_text(pin: Anchor) -> String {
    match pin {
        Anchor::Start => "start".to_string(),
        Anchor::End => "end".to_string(),
        Anchor::After(byte) => format!("after {}", byte_text(byte)),
        Anchor::Before(byte) => format!("before {}", byte_text(byte)),
    }
}

pub(crate) fn pin_from(text: &str) -> Option<Anchor> {
    match text {
        "start" => return Some(Anchor::Start),
        "end" => return Some(Anchor::End),
        _ => {}
    }

    let (side, byte) = text.split_once(' ')?;
    let byte = byte_from(byte)?;

    match side {
        "after" => Some(Anchor::After(byte)),
        "before" => Some(Anchor::Before(byte)),
        _ => None,
    }
}

pub(crate) fn id_text(id: OpId) -> String {
    format!("{:x}:{}", id.replica, id.lamport)
}

pub(crate) fn id_from(text: &str) -> Option<OpId> {
    let (replica, lamport) = text.split_once(':')?;

    Some(OpId { lamport: lamport.parse().ok()?, replica: u64::from_str_radix(replica, 16).ok()? })
}

fn byte_text(byte: Byte) -> String {
    format!("{}:{}:{}", id_text(byte.insert.op), byte.insert.cut, byte.at)
}

fn byte_from(text: &str) -> Option<Byte> {
    let parts: Vec<&str> = text.split(':').collect();
    let [replica, lamport, cut, at] = parts.as_slice() else {
        return None;
    };
    let op = OpId { lamport: lamport.parse().ok()?, replica: u64::from_str_radix(replica, 16).ok()? };

    Some(Byte { insert: Insert { op, cut: cut.parse().ok()? }, at: at.parse().ok()? })
}

fn put_id(out: &mut Vec<u8>, id: OpId) {
    put(out, id.lamport);
    put(out, id.replica);
}

fn put_byte(out: &mut Vec<u8>, byte: Byte) {
    put_id(out, byte.insert.op);
    put(out, byte.insert.cut as u64);
    put(out, byte.at as u64);
}

fn put_cut(out: &mut Vec<u8>, cut: &Cut, text: &str) {
    match cut.after {
        Some(byte) => {
            put(out, 1);
            put_byte(out, byte);
        }
        None => put(out, 0),
    }

    put(out, cut.removed.len() as u64);

    for run in &cut.removed {
        put_byte(out, run.from);
        put(out, run.len as u64);
    }

    put(out, text.len() as u64);
    out.extend(text.as_bytes());
}

fn size(reader: &mut Reader) -> Option<usize> {
    usize::try_from(reader.number()?).ok()
}

fn id(reader: &mut Reader) -> Option<OpId> {
    let lamport = reader.number()?;
    let replica = reader.number()?;

    Some(OpId { lamport, replica })
}

fn byte(reader: &mut Reader) -> Option<Byte> {
    let op = id(reader)?;
    let cut = size(reader)?;
    let at = size(reader)?;

    Some(Byte { insert: Insert { op, cut }, at })
}

fn ids(reader: &mut Reader, count: u64) -> Option<Vec<OpId>> {
    let mut ids = Vec::new();

    for _ in 0..count {
        ids.push(id(reader)?);
    }

    Some(ids)
}

fn cuts(reader: &mut Reader, count: u64) -> Option<(Vec<Cut>, Vec<String>)> {
    let mut cuts = Vec::new();
    let mut texts = Vec::new();

    for _ in 0..count {
        let (cut, text) = cut(reader)?;

        cuts.push(cut);
        texts.push(text);
    }

    Some((cuts, texts))
}

fn cut(reader: &mut Reader) -> Option<(Cut, String)> {
    let after = match reader.number()? {
        0 => None,
        1 => Some(byte(reader)?),
        _ => return None,
    };
    let mut removed = Vec::new();

    for _ in 0..reader.number()? {
        let from = byte(reader)?;
        let len = size(reader)?;

        removed.push(Run { from, len });
    }

    let len = size(reader)?;
    let text = String::from_utf8(reader.take(len)?.to_vec()).ok()?;

    Some((Cut { after, removed }, text))
}

#[cfg(test)]
#[path = "tests/ops.rs"]
mod tests;
