use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use crate::wire::{Reader, put};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct OpId {
    pub(crate) lamport: u64,
    pub(crate) replica: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Name {
    pub(crate) op: OpId,
    pub(crate) cut: usize,
    pub(crate) at: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Cut {
    pub(crate) after: Option<Name>,
    pub(crate) removed: Vec<(Name, usize)>,
    pub(crate) text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Did {
    Edit(Vec<Cut>),
    Undo(Vec<OpId>),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Op {
    pub(crate) id: OpId,
    pub(crate) seq: u64,
    pub(crate) did: Did,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pin {
    Start,
    End,
    After(Name),
    Before(Name),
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

                for cut in cuts {
                    put_cut(&mut out, cut);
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
        let did = match kind {
            EDIT => Did::Edit(cuts(&mut reader, count)?),
            UNDO => Did::Undo(ids(&mut reader, count)?),
            _ => return None,
        };

        ops.push(Op { id, seq, did });
    }

    Some(ops)
}

pub(crate) fn pin_text(pin: Pin) -> String {
    match pin {
        Pin::Start => "start".to_string(),
        Pin::End => "end".to_string(),
        Pin::After(name) => format!("after {}", name_text(name)),
        Pin::Before(name) => format!("before {}", name_text(name)),
    }
}

pub(crate) fn pin_from(text: &str) -> Option<Pin> {
    match text {
        "start" => return Some(Pin::Start),
        "end" => return Some(Pin::End),
        _ => {}
    }

    let (side, name) = text.split_once(' ')?;
    let name = name_from(name)?;

    match side {
        "after" => Some(Pin::After(name)),
        "before" => Some(Pin::Before(name)),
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

fn name_text(name: Name) -> String {
    format!("{}:{}:{}", id_text(name.op), name.cut, name.at)
}

fn name_from(text: &str) -> Option<Name> {
    let parts: Vec<&str> = text.split(':').collect();
    let [replica, lamport, cut, at] = parts.as_slice() else {
        return None;
    };
    let op = OpId { lamport: lamport.parse().ok()?, replica: u64::from_str_radix(replica, 16).ok()? };

    Some(Name { op, cut: cut.parse().ok()?, at: at.parse().ok()? })
}

fn put_id(out: &mut Vec<u8>, id: OpId) {
    put(out, id.lamport);
    put(out, id.replica);
}

fn put_name(out: &mut Vec<u8>, name: Name) {
    put_id(out, name.op);
    put(out, name.cut as u64);
    put(out, name.at as u64);
}

fn put_cut(out: &mut Vec<u8>, cut: &Cut) {
    match cut.after {
        Some(name) => {
            put(out, 1);
            put_name(out, name);
        }
        None => put(out, 0),
    }

    put(out, cut.removed.len() as u64);

    for &(name, len) in &cut.removed {
        put_name(out, name);
        put(out, len as u64);
    }

    put(out, cut.text.len() as u64);
    out.extend(cut.text.as_bytes());
}

fn size(reader: &mut Reader) -> Option<usize> {
    usize::try_from(reader.number()?).ok()
}

fn id(reader: &mut Reader) -> Option<OpId> {
    let lamport = reader.number()?;
    let replica = reader.number()?;

    Some(OpId { lamport, replica })
}

fn name(reader: &mut Reader) -> Option<Name> {
    let op = id(reader)?;
    let cut = size(reader)?;
    let at = size(reader)?;

    Some(Name { op, cut, at })
}

fn ids(reader: &mut Reader, count: u64) -> Option<Vec<OpId>> {
    let mut ids = Vec::new();

    for _ in 0..count {
        ids.push(id(reader)?);
    }

    Some(ids)
}

fn cuts(reader: &mut Reader, count: u64) -> Option<Vec<Cut>> {
    let mut cuts = Vec::new();

    for _ in 0..count {
        cuts.push(cut(reader)?);
    }

    Some(cuts)
}

fn cut(reader: &mut Reader) -> Option<Cut> {
    let after = match reader.number()? {
        0 => None,
        1 => Some(name(reader)?),
        _ => return None,
    };
    let mut removed = Vec::new();

    for _ in 0..reader.number()? {
        let from = name(reader)?;
        let len = size(reader)?;

        removed.push((from, len));
    }

    let len = size(reader)?;
    let text = String::from_utf8(reader.take(len)?.to_vec()).ok()?;

    Some(Cut { after, removed, text })
}

#[cfg(test)]
#[path = "tests/ops.rs"]
mod tests;
