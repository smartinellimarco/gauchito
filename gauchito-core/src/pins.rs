use crate::btree::Tree;
use crate::splice::{Author, Gravity, Splice, phi};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PinId(pub(crate) usize);

// Every pin of a buffer: a position that follows the text, with the gravity that says where it
// goes when text is put in right at it.
#[derive(Default)]
pub struct Pins {
    next_id: usize,
    tree: Tree<PinId, Gravity>,
}

impl Pins {
    pub fn add_many(&mut self, pins: &[(usize, Gravity)]) -> Vec<PinId> {
        let ids: Vec<PinId> = (self.next_id..self.next_id + pins.len()).map(PinId).collect();
        self.next_id += pins.len();
        let points: Vec<(PinId, usize, Gravity)> = ids.iter().zip(pins).map(|(&id, &(at, gravity))| (id, at, gravity)).collect();
        self.tree.insert_many(&points);
        ids
    }

    pub fn remove_many(&mut self, ids: &[PinId]) {
        self.tree.remove_many(ids);
    }

    pub fn has(&self, id: PinId) -> bool {
        self.tree.has(id)
    }

    pub fn offset(&self, id: PinId) -> usize {
        self.tree.offset(id)
    }

    pub fn gravity(&self, id: PinId) -> Gravity {
        self.tree.value(id)
    }

    // Moves pins by id, each keeping its gravity; one that is gone is skipped.
    pub fn place(&mut self, moves: &[(PinId, usize)]) {
        self.tree.move_many(moves);
    }

    pub fn pins_in(&self, from: usize, to: usize) -> impl Iterator<Item = PinId> + use<> {
        self.tree.in_range(from, to).into_iter().map(|(id, _)| id)
    }

    // `start` and `end` become the ends of one range.
    pub fn pair(&mut self, start: PinId, end: PinId) {
        self.tree.pair(start, end);
    }

    // The pairs that start before `at` and end after it, as their two ends.
    pub fn crossing(&self, at: usize) -> Vec<(PinId, PinId)> {
        self.tree.crossing(at)
    }

    // The start of every pair that overlaps [from, to): it crosses `from`, or has an end inside.
    pub fn ranges_in(&self, from: usize, to: usize) -> Vec<PinId> {
        let crossing = self.crossing(from).into_iter().map(|(start, _)| start);
        let inside = self.pins_in(from, to).filter_map(|id| self.tree.pair_of(id));
        let mut starts: Vec<PinId> = crossing.chain(inside).collect();
        starts.sort();
        starts.dedup();
        starts
    }

    // Moves every pin over the splice, as `phi` says, and answers the ones its cut swallowed, each
    // with how far past p it was, so an undo can put them back.
    pub fn apply(&mut self, s: &Splice, by: Option<Author>) -> Vec<(PinId, usize)> {
        let (p, q) = (s.p(), s.q());
        let swallowed = if q > p {
            self.tree.in_range(p, q + 1).into_iter().map(|(id, at)| (id, at - p)).collect()
        } else {
            Vec::new()
        };
        let delta = s.text().len() as isize - (q - p) as isize;
        self.tree.edit(p, q, delta, |at, gravity| phi(s, by, at, gravity));
        swallowed
    }
}

#[cfg(test)]
#[path = "tests/pins.rs"]
mod tests;
