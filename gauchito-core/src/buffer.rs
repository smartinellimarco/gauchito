use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::anyhow;
use ropey::Rope;

use crate::fragments::{Fragments, Missing};
use crate::marks::{MarkId, Marks, Namespace, Read, Spec};
use crate::splice::{Author, Edit, Gravity, Splice};

static NEXT_BUFFER_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub usize);

impl BufferId {
    pub fn next() -> Self {
        BufferId(NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed))
    }
}

pub struct Buffer {
    pub id: BufferId,
    text: Rope,
    version: u64,
    fragments: Fragments,
    pub(crate) marks: Marks,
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
        Buffer {
            id: BufferId::next(),
            fragments: Fragments::new(text.len()),
            text,
            version: 0,
            marks: Marks::default(),
        }
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn apply(&mut self, batch: &[Splice], by: Option<Author>) -> Option<(u64, Vec<Edit>)> {
        assert!(is_batch(batch), "the splices of a batch don't overlap");

        if batch.is_empty() {
            return None;
        }

        let carried = self.carried(by);
        let cuts = self.cut(batch);

        self.version += 1;
        self.fragments.edit(self.version, &cuts);

        for (id, to, pos) in carried {
            self.carry(id, to, pos, &cuts);
        }

        Some((self.version, edits(cuts)))
    }

    pub fn undo(&mut self, versions: &[u64]) -> Result<Option<(u64, Vec<Edit>)>, Missing> {
        if versions.is_empty() {
            return Ok(None);
        }

        let batch = self.fragments.undo(self.version + 1, versions, &self.text)?;
        let cuts = self.cut(&batch);

        self.version += 1;

        Ok(Some((self.version, edits(cuts))))
    }

    pub fn map(&self, pos: usize, v: u64, gravity: Gravity) -> Result<usize, Missing> {
        self.fragments.map(pos, v, gravity)
    }

    pub fn forget(&mut self, v: u64) {
        self.fragments.forget(v);
    }

    pub fn replace(&mut self, bytes: &[u8]) -> anyhow::Result<Option<(u64, Vec<Edit>)>> {
        let new = utf8(bytes)?;
        let old = self.text.to_string();

        Ok(self.apply(&crate::diff::splices(&old, new), None))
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

    fn cut(&mut self, batch: &[Splice]) -> Vec<(Splice, String)> {
        let mut cuts = Vec::new();

        for i in ordered(batch) {
            let splice = &batch[i];
            let removed = splice.apply(&mut self.text).text().to_string();

            cuts.push((splice.clone(), removed));
        }

        cuts
    }

    fn carried(&self, by: Option<Author>) -> Vec<(MarkId, bool, usize)> {
        match by {
            Some(author) => self.marks.carried(&self.fragments, author),
            None => Vec::new(),
        }
    }

    fn carry(&mut self, id: MarkId, to: bool, pos: usize, cuts: &[(Splice, String)]) {
        let first = cuts.partition_point(|(splice, _)| splice.p() > pos);

        for (i, (splice, _)) in cuts.iter().enumerate().skip(first) {
            if splice.q() < pos {
                return;
            }

            if !splice.text().is_empty() {
                let anchor = self.fragments.after_insert(self.version, i, splice.text().len());

                self.marks.hold(id, to, anchor);

                return;
            }
        }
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
