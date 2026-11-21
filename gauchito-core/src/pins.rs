use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::splice::{Author, Gravity, Splice, phi};

// Wide nodes keep the tree shallow: a million pins sit three levels down. A node under MIN joins a
// sibling, so a tree that shrank stays as shallow as one built at that size.
const MAX: usize = 32;
const MIN: usize = MAX / 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PinId(usize);

// Owns a pin: dropping it gives the pin back, without needing the tree at hand.
#[derive(Debug)]
pub struct Pin {
    id: PinId,
    released: Rc<RefCell<Vec<PinId>>>,
}

impl Pin {
    pub fn id(&self) -> PinId {
        self.id
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        self.released.borrow_mut().push(self.id);
    }
}

type NodeId = usize;

struct Item {
    id: PinId,
    at: isize,
    gravity: Gravity,
}

enum Kind {
    Leaf(Vec<Item>),
    Inner(Vec<NodeId>),
}

// Offsets count from `origin`, which counts from the parent's, so an edit moves a whole subtree
// by changing one number, as Neovim's marktree does. `first` and `last` are the offsets at both
// ends of the subtree, from its origin: the pins are in order, so they are all routing needs.
// `cover` holds the pairs that start before the subtree and end after it, by their start.
struct Node {
    parent: Option<NodeId>,
    origin: isize,
    first: isize,
    last: isize,
    cover: HashSet<PinId>,
    kind: Kind,
}

impl Node {
    fn leaf() -> Self {
        Node {
            parent: None,
            origin: 0,
            first: 0,
            last: 0,
            cover: HashSet::new(),
            kind: Kind::Leaf(Vec::new()),
        }
    }
}

// The nodes a pair covers, so it leaves them when it moves or goes.
struct Pair {
    end: PinId,
    nodes: Vec<NodeId>,
}

// Every pin of a buffer, in offset order, in a B+ tree.
pub struct Pins {
    next_id: usize,
    nodes: Vec<Node>,
    free: Vec<NodeId>,
    root: NodeId,
    leaf_of: HashMap<PinId, NodeId>,
    pairs: HashMap<PinId, Pair>,
    // Either end of a pair to its start.
    pair_of: HashMap<PinId, PinId>,
    // Pins whose handle was dropped; taken out the next time the tree changes.
    released: Rc<RefCell<Vec<PinId>>>,
}

impl Default for Pins {
    fn default() -> Self {
        Pins {
            next_id: 0,
            nodes: vec![Node::leaf()],
            free: Vec::new(),
            root: 0,
            leaf_of: HashMap::new(),
            pairs: HashMap::new(),
            pair_of: HashMap::new(),
            released: Rc::default(),
        }
    }
}

impl Pins {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, offset: usize, gravity: Gravity) -> Pin {
        self.prune();
        let id = PinId(self.next_id);
        self.next_id += 1;
        self.insert(id, offset as isize, gravity);
        Pin {
            id,
            released: self.released.clone(),
        }
    }

    // Many pins at once; among equal offsets they go after the pins already there, in the order
    // given, as one by one would. A batch large next to the tree rebuilds it from the merged list in
    // one pass, which beats a path down per pin once it is a sixteenth of the tree.
    pub fn add_many(&mut self, pins: &[(usize, Gravity)]) -> Vec<Pin> {
        self.prune();
        let first = self.next_id;
        self.next_id += pins.len();
        let ids: Vec<PinId> = (first..self.next_id).map(PinId).collect();
        if pins.len() * 16 < self.leaf_of.len() {
            for (&id, &(at, gravity)) in ids.iter().zip(pins) {
                self.insert(id, at as isize, gravity);
            }
        } else {
            let mut fresh: Vec<(isize, PinId, Gravity)> =
                ids.iter().zip(pins).map(|(&id, &(at, gravity))| (at as isize, id, gravity)).collect();
            fresh.sort_by_key(|&(at, _, _)| at);
            let mut old = Vec::new();
            self.walk(self.root, 0, &mut old);
            let mut merged = Vec::with_capacity(old.len() + fresh.len());
            let (mut a, mut b) = (old.into_iter().peekable(), fresh.into_iter().peekable());
            while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
                merged.push(if x.0 <= y.0 { a.next() } else { b.next() }.expect("peeked"));
            }
            merged.extend(a.chain(b));
            self.rebuild(merged);
        }
        ids.into_iter().map(|id| Pin { id, released: self.released.clone() }).collect()
    }

    pub fn offset(&self, pin: &Pin) -> usize {
        let leaf = self.leaf_of[&pin.id];
        (self.base(leaf) + self.item(leaf, pin.id).at) as usize
    }

    pub fn gravity(&self, pin: &Pin) -> Gravity {
        self.item(self.leaf_of[&pin.id], pin.id).gravity
    }

    pub fn set_offset(&mut self, pin: &Pin, offset: usize) {
        self.prune();
        if self.offset(pin) == offset {
            return;
        }
        let gravity = self.remove(pin.id);
        self.insert(pin.id, offset as isize, gravity);
        self.recover_pair_of(pin.id);
    }

    pub fn set_gravity(&mut self, pin: &Pin, gravity: Gravity) {
        self.prune();
        if self.gravity(pin) == gravity {
            return;
        }
        let offset = self.offset(pin);
        self.remove(pin.id);
        self.insert(pin.id, offset as isize, gravity);
        self.recover_pair_of(pin.id);
    }

    // `start` and `end` become the ends of one range, so `crossing` finds it from inside.
    pub fn pair(&mut self, start: &Pin, end: &Pin) {
        self.prune();
        let pair = Pair {
            end: end.id,
            nodes: Vec::new(),
        };
        self.pairs.insert(start.id, pair);
        self.pair_of.insert(start.id, start.id);
        self.pair_of.insert(end.id, start.id);
        self.recover(start.id);
    }

    // The pairs that start before `at` and end after it, as their two ends. A pair that covers the
    // leaf of `at` sits on its path; one that doesn't has an end in that leaf.
    pub fn crossing(&mut self, at: usize) -> Vec<(PinId, PinId)> {
        self.prune();
        let at = isize::try_from(at).unwrap_or(isize::MAX);
        let (leaf, _) = self.route(at - 1);
        let mut starts: Vec<PinId> = Vec::new();
        let mut node = Some(leaf);
        while let Some(n) = node {
            starts.extend(&self.nodes[n].cover);
            node = self.nodes[n].parent;
        }
        if let Kind::Leaf(items) = &self.nodes[leaf].kind {
            starts.extend(items.iter().filter_map(|item| self.pair_of.get(&item.id)));
        }
        starts.sort_by_key(|id| id.0);
        starts.dedup();
        starts
            .into_iter()
            .map(|start| (start, self.pairs[&start].end))
            .filter(|&(start, end)| self.at(start) < at && at < self.at(end))
            .collect()
    }

    // Everything past q shifts as a block. The pins in [p, q] are one run in the tree's order and
    // land on p or p + n, maybe crossing each other, so they are sorted by where they land and
    // written back over the same slots: the tree keeps its shape, and only a pair whose end changed
    // leaf is put back on what it covers. A cut answers the pins it swallowed, each with how far
    // past p it was, so an undo can put them back.
    pub fn apply(&mut self, s: &Splice, by: Option<Author>) -> Vec<(PinId, usize)> {
        self.prune();
        let (p, q) = (s.p() as isize, s.q() as isize);
        let mut slots = Vec::new();
        self.slots(self.root, 0, p, q + 1, &mut slots);
        let swallowed: Vec<(PinId, usize)> = if q > p {
            slots
                .iter()
                .map(|&(leaf, i, base)| {
                    let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("slots are in leaves") };
                    (items[i].id, (base + items[i].at - p) as usize)
                })
                .collect()
        } else {
            Vec::new()
        };

        let delta = s.text().len() as isize - (q - p);
        if delta != 0 {
            self.shift(self.root, 0, q, delta);
        }

        let mut landed: Vec<(usize, Item)> = slots
            .iter()
            .map(|&(leaf, i, base)| {
                let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("slots are in leaves") };
                let item = &items[i];
                let at = phi(s, by, (base + item.at) as usize, item.gravity);
                (at, Item { id: item.id, at: 0, gravity: item.gravity })
            })
            .collect();
        landed.sort_by_key(|&(at, _)| at);

        let mut moved = Vec::new();
        for (&(leaf, i, base), (at, mut item)) in slots.iter().zip(landed) {
            item.at = at as isize - base;
            if self.leaf_of.insert(item.id, leaf) != Some(leaf)
                && let Some(&start) = self.pair_of.get(&item.id)
            {
                moved.push(start);
            }
            let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("slots are in leaves") };
            items[i] = item;
        }
        let mut leaves: Vec<NodeId> = slots.iter().map(|&(leaf, _, _)| leaf).collect();
        leaves.dedup();
        for leaf in leaves {
            self.refresh(leaf);
        }
        moved.sort_by_key(|id| id.0);
        moved.dedup();
        for start in moved {
            self.recover(start);
        }
        swallowed
    }

    pub fn offset_of(&self, id: PinId) -> Option<usize> {
        self.leaf_of.contains_key(&id).then(|| self.at(id) as usize)
    }

    pub fn gravity_of(&self, id: PinId) -> Option<Gravity> {
        let leaf = *self.leaf_of.get(&id)?;
        Some(self.item(leaf, id).gravity)
    }

    // Moves pins by id, each keeping its gravity; one that is gone is skipped. Many at once rebuild
    // the tree, as many adds do.
    pub fn place(&mut self, moves: &[(PinId, usize)]) {
        self.prune();
        let moves: Vec<(PinId, usize)> = moves.iter().copied().filter(|(id, _)| self.leaf_of.contains_key(id)).collect();
        if moves.len() * 16 < self.leaf_of.len() {
            for (id, at) in moves {
                let gravity = self.remove(id);
                self.insert(id, at as isize, gravity);
                self.recover_pair_of(id);
            }
            return;
        }
        let to: HashMap<PinId, usize> = moves.into_iter().collect();
        let mut items = Vec::new();
        self.walk(self.root, 0, &mut items);
        for item in &mut items {
            if let Some(&at) = to.get(&item.1) {
                item.0 = at as isize;
            }
        }
        items.sort_by_key(|&(at, _, _)| at);
        self.rebuild(items);
    }

    pub fn pins_in(&mut self, from: usize, to: usize) -> impl Iterator<Item = PinId> + '_ {
        self.prune();
        let mut found = Vec::new();
        let (from, to) = (isize::try_from(from), isize::try_from(to));
        self.collect(self.root, 0, from.unwrap_or(isize::MAX), to.unwrap_or(isize::MAX), &mut found);
        found.into_iter().map(|(id, _)| id)
    }

    // Live pins only: a released one still sits in the tree until the next change.
    pub fn len(&self) -> usize {
        self.leaf_of.len() - self.released.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    // Every pair that loses an end goes first. A release large next to the tree rebuilds it from what
    // is left, as a large add does.
    fn prune(&mut self) {
        let released = std::mem::take(&mut *self.released.borrow_mut());
        if released.is_empty() {
            return;
        }
        let starts: HashSet<PinId> = released.iter().filter_map(|id| self.pair_of.get(id).copied()).collect();
        for start in starts {
            self.unpair(start);
        }
        if released.len() * 16 < self.leaf_of.len() {
            for id in released {
                self.remove(id);
            }
            return;
        }
        let gone: HashSet<PinId> = released.into_iter().collect();
        let mut kept = Vec::new();
        self.walk(self.root, 0, &mut kept);
        kept.retain(|(_, id, _)| !gone.contains(id));
        self.rebuild(kept);
    }

    // Where `node`'s offsets count from, on the text.
    fn base(&self, node: NodeId) -> isize {
        let mut base = 0;
        let mut at = Some(node);
        while let Some(node) = at {
            base += self.nodes[node].origin;
            at = self.nodes[node].parent;
        }
        base
    }

    fn at(&self, id: PinId) -> isize {
        let leaf = self.leaf_of[&id];
        self.base(leaf) + self.item(leaf, id).at
    }

    fn unpair(&mut self, start: PinId) {
        self.uncover(start);
        let pair = self.pairs.remove(&start).expect("a pair is kept by its start");
        self.pair_of.remove(&start);
        self.pair_of.remove(&pair.end);
    }

    fn uncover(&mut self, start: PinId) {
        let pair = self.pairs.get_mut(&start).expect("a pair is kept by its start");
        for node in std::mem::take(&mut pair.nodes) {
            self.nodes[node].cover.remove(&start);
        }
    }

    fn recover_pair_of(&mut self, id: PinId) {
        if let Some(start) = self.pair_of.get(&id).copied() {
            self.recover(start);
        }
    }

    // Puts a pair on the nodes it covers now, unless one of its ends is out of the tree for a moment.
    fn recover(&mut self, start: PinId) {
        self.uncover(start);
        let end = self.pairs[&start].end;
        if !self.leaf_of.contains_key(&start) || !self.leaf_of.contains_key(&end) {
            return;
        }
        let covered = self.covered(start, end);
        for &node in &covered {
            self.nodes[node].cover.insert(start);
        }
        self.pairs.get_mut(&start).expect("a pair is kept by its start").nodes = covered;
    }

    // The fewest nodes that hold every pin strictly between `start` and `end`, as a segment tree
    // splits a range: the siblings between the two paths below where they part. None when the ends
    // share a leaf or have crossed.
    fn covered(&self, start: PinId, end: PinId) -> Vec<NodeId> {
        if self.leaf_of[&start] == self.leaf_of[&end] {
            return Vec::new();
        }
        let (s, e) = (self.path(start), self.path(end));
        let leaf = s.len() - 1;
        let Some(d) = (0..s.len()).find(|&i| s[i].1 != e[i].1) else { return Vec::new() };
        if d == leaf || s[d].1 > e[d].1 {
            return Vec::new();
        }
        let children = |node: NodeId| match &self.nodes[node].kind {
            Kind::Inner(children) => children,
            Kind::Leaf(_) => unreachable!("a path runs through inner nodes above its leaf"),
        };
        let mut out = children(s[d].0)[s[d].1 + 1..e[d].1].to_vec();
        for i in d + 1..leaf {
            out.extend(&children(s[i].0)[s[i].1 + 1..]);
            out.extend(&children(e[i].0)[..e[i].1]);
        }
        out
    }

    // From the root to the pin: each node and which child, or which item in the leaf, comes next.
    fn path(&self, id: PinId) -> Vec<(NodeId, usize)> {
        let leaf = self.leaf_of[&id];
        let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("pins live in leaves") };
        let mut path = vec![(leaf, items.iter().position(|item| item.id == id).expect("leaf_of mirrors the leaves"))];
        let mut node = leaf;
        while let Some(parent) = self.nodes[node].parent {
            let Kind::Inner(children) = &self.nodes[parent].kind else { unreachable!("a parent is inner") };
            path.push((parent, children.iter().position(|&c| c == node).expect("a child is in its parent")));
            node = parent;
        }
        path.reverse();
        path
    }

    fn item(&self, leaf: NodeId, id: PinId) -> &Item {
        let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("pins live in leaves") };
        items.iter().find(|item| item.id == id).expect("leaf_of mirrors the leaves")
    }

    // After every pin at `at` or before it, so pins at one offset keep the order they came in.
    fn insert(&mut self, id: PinId, at: isize, gravity: Gravity) {
        let (leaf, base) = self.route(at);
        let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("route ends on a leaf") };
        let i = items.iter().position(|item| base + item.at > at).unwrap_or(items.len());
        items.insert(i, Item { id, at: at - base, gravity });
        let full = items.len() > MAX;
        self.leaf_of.insert(id, leaf);
        self.refresh(leaf);
        if full {
            self.split(leaf);
        }
    }

    // The leaf holding the first pin past `at`, or the last leaf, and where its offsets count from.
    fn route(&self, at: isize) -> (NodeId, isize) {
        let mut node = self.root;
        let mut base = 0;
        loop {
            base += self.nodes[node].origin;
            let Kind::Inner(children) = &self.nodes[node].kind else { return (node, base) };
            let past = children
                .iter()
                .find(|&&c| base + self.nodes[c].origin + self.nodes[c].last > at);
            node = *past.unwrap_or(children.last().expect("an inner node has children"));
        }
    }

    fn remove(&mut self, id: PinId) -> Gravity {
        let leaf = self.leaf_of.remove(&id).expect("a pin is in the tree until removed");
        let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("pins live in leaves") };
        let i = items.iter().position(|item| item.id == id).expect("leaf_of mirrors the leaves");
        let gravity = items.remove(i).gravity;
        if items.is_empty() {
            self.detach(leaf);
        } else {
            self.refresh(leaf);
            self.rebalance(leaf);
        }
        gravity
    }

    // An empty node leaves its parent.
    fn detach(&mut self, node: NodeId) {
        let Some(parent) = self.nodes[node].parent else { return };
        let Kind::Inner(children) = &mut self.nodes[parent].kind else { unreachable!("a parent is inner") };
        children.retain(|&c| c != node);
        let empty = children.is_empty();
        for start in std::mem::take(&mut self.nodes[node].cover) {
            self.pairs.get_mut(&start).expect("a pair is kept by its start").nodes.retain(|&n| n != node);
        }
        self.free.push(node);
        if empty && parent != self.root {
            return self.detach(parent);
        }
        if empty {
            self.nodes[parent] = Node::leaf();
            return;
        }
        self.refresh(parent);
        self.rebalance(parent);
    }

    fn size(&self, node: NodeId) -> usize {
        match &self.nodes[node].kind {
            Kind::Leaf(items) => items.len(),
            Kind::Inner(children) => children.len(),
        }
    }

    // A node under MIN joins its next sibling, or its previous one when it is the last.
    fn rebalance(&mut self, node: NodeId) {
        let Some(parent) = self.nodes[node].parent else { return self.shrink_root() };
        if self.size(node) >= MIN {
            return;
        }
        let Kind::Inner(children) = &self.nodes[parent].kind else { unreachable!("a parent is inner") };
        if children.len() == 1 {
            return self.rebalance(parent);
        }
        let i = children.iter().position(|&c| c == node).expect("a child is in its parent");
        let (left, right) = if i + 1 < children.len() { (node, children[i + 1]) } else { (children[i - 1], node) };
        self.merge(left, right);
        self.rebalance(parent);
    }

    // `right` moves into `left`, counted from `left`'s origin; past MAX the two split again. A pair
    // over both is over what they become; one over only one has an end in the other, and is put back
    // on whatever it covers after.
    fn merge(&mut self, left: NodeId, right: NodeId) {
        let right_cover = std::mem::take(&mut self.nodes[right].cover);
        let both: Vec<PinId> = right_cover.intersection(&self.nodes[left].cover).copied().collect();
        for start in &both {
            self.pairs.get_mut(start).expect("a pair is kept by its start").nodes.retain(|&n| n != right);
        }
        let one: Vec<PinId> = right_cover
            .symmetric_difference(&self.nodes[left].cover)
            .copied()
            .collect();
        for &start in &one {
            self.uncover(start);
        }
        let shift = self.nodes[right].origin - self.nodes[left].origin;
        let kind = std::mem::replace(&mut self.nodes[right].kind, Kind::Leaf(Vec::new()));
        match kind {
            Kind::Leaf(mut items) => {
                for item in &mut items {
                    item.at += shift;
                    self.leaf_of.insert(item.id, left);
                }
                let Kind::Leaf(into) = &mut self.nodes[left].kind else { unreachable!("siblings are alike") };
                into.extend(items);
            }
            Kind::Inner(children) => {
                for &c in &children {
                    self.nodes[c].origin += shift;
                    self.nodes[c].parent = Some(left);
                }
                let Kind::Inner(into) = &mut self.nodes[left].kind else { unreachable!("siblings are alike") };
                into.extend(children);
            }
        }
        let parent = self.nodes[right].parent.expect("a sibling has a parent");
        let Kind::Inner(children) = &mut self.nodes[parent].kind else { unreachable!("a parent is inner") };
        children.retain(|&c| c != right);
        self.free.push(right);
        self.refresh(left);
        if self.size(left) > MAX {
            self.split(left);
        }
        for start in one {
            self.recover(start);
        }
    }

    // A root with one child hands it the tree.
    fn shrink_root(&mut self) {
        while let Kind::Inner(children) = &self.nodes[self.root].kind
            && children.len() == 1
        {
            let (old, child) = (self.root, children[0]);
            self.nodes[child].origin += self.nodes[old].origin;
            self.nodes[child].parent = None;
            self.free.push(old);
            self.root = child;
        }
    }

    // Both halves keep the origin, so no offset under them changes.
    fn split(&mut self, node: NodeId) {
        let kind = match &mut self.nodes[node].kind {
            Kind::Leaf(items) => Kind::Leaf(items.split_off(items.len() / 2)),
            Kind::Inner(children) => Kind::Inner(children.split_off(children.len() / 2)),
        };
        let parent = match self.nodes[node].parent {
            Some(parent) => parent,
            None => {
                let root = self.alloc(Node {
                    kind: Kind::Inner(vec![node]),
                    ..Node::leaf()
                });
                self.nodes[node].parent = Some(root);
                self.root = root;
                root
            }
        };
        let sibling = self.alloc(Node {
            parent: Some(parent),
            origin: self.nodes[node].origin,
            kind,
            ..Node::leaf()
        });
        match &self.nodes[sibling].kind {
            Kind::Leaf(items) => {
                for item in items {
                    self.leaf_of.insert(item.id, sibling);
                }
            }
            Kind::Inner(children) => {
                for &c in children.clone().iter() {
                    self.nodes[c].parent = Some(sibling);
                }
            }
        }
        let Kind::Inner(children) = &mut self.nodes[parent].kind else { unreachable!("a parent is inner") };
        let at = children.iter().position(|&c| c == node).expect("a child is in its parent");
        children.insert(at + 1, sibling);
        let full = children.len() > MAX;
        self.refresh(node);
        self.refresh(sibling);
        // What covered the node covers both halves. A pair with one end in a split leaf and the other
        // past both halves may now cover the half it isn't in; with both ends here it covers neither.
        let cover = self.nodes[node].cover.clone();
        for &start in &cover {
            self.pairs.get_mut(&start).expect("a pair is kept by its start").nodes.push(sibling);
        }
        self.nodes[sibling].cover = cover;
        let here = |id: &PinId| self.leaf_of.get(id).is_some_and(|&leaf| leaf == node || leaf == sibling);
        let mut ends: Vec<PinId> = [node, sibling]
            .iter()
            .flat_map(|&n| match &self.nodes[n].kind {
                Kind::Leaf(items) => items.iter().filter_map(|item| self.pair_of.get(&item.id).copied()).collect(),
                Kind::Inner(_) => Vec::new(),
            })
            .filter(|start| !(here(start) && here(&self.pairs[start].end)))
            .collect();
        ends.sort_by_key(|id| id.0);
        ends.dedup();
        for start in ends {
            self.recover(start);
        }
        if full {
            self.split(parent);
        }
    }

    // Every pin in order, with its offset and gravity.
    fn walk(&self, node: NodeId, base: isize, out: &mut Vec<(isize, PinId, Gravity)>) {
        let n = &self.nodes[node];
        let base = base + n.origin;
        match &n.kind {
            Kind::Leaf(items) => out.extend(items.iter().map(|item| (base + item.at, item.id, item.gravity))),
            Kind::Inner(children) => {
                for &c in children {
                    self.walk(c, base, out);
                }
            }
        }
    }

    // A tree bottom up from pins in order: nodes three quarters full, spread evenly so none falls
    // under MIN, leaves counting from their first pin and inner nodes from 0. Every pair loses its
    // nodes, to be put back on the new ones.
    fn build(&mut self, items: Vec<(isize, PinId, Gravity)>) {
        self.nodes.clear();
        self.free.clear();
        self.leaf_of.clear();
        for pair in self.pairs.values_mut() {
            pair.nodes.clear();
        }
        let mut level = Vec::new();
        for chunk in even(&items) {
            let origin = chunk.first().map_or(0, |&(at, _, _)| at);
            let leaf = chunk.iter().map(|&(at, id, gravity)| Item { id, at: at - origin, gravity }).collect();
            let node = self.alloc(Node { origin, kind: Kind::Leaf(leaf), ..Node::leaf() });
            for &(_, id, _) in chunk {
                self.leaf_of.insert(id, node);
            }
            self.bound(node);
            level.push(node);
        }
        while level.len() > 1 {
            let mut up = Vec::new();
            for chunk in even(&level) {
                let node = self.alloc(Node { kind: Kind::Inner(chunk.to_vec()), ..Node::leaf() });
                for &c in chunk {
                    self.nodes[c].parent = Some(node);
                }
                self.bound(node);
                up.push(node);
            }
            level = up;
        }
        self.root = match level.first() {
            Some(&root) => root,
            None => self.alloc(Node::leaf()),
        };
    }

    fn rebuild(&mut self, items: Vec<(isize, PinId, Gravity)>) {
        self.build(items);
        let starts: Vec<PinId> = self.pairs.keys().copied().collect();
        for start in starts {
            self.recover(start);
        }
    }

    fn alloc(&mut self, node: Node) -> NodeId {
        match self.free.pop() {
            Some(id) => {
                self.nodes[id] = node;
                id
            }
            None => {
                self.nodes.push(node);
                self.nodes.len() - 1
            }
        }
    }

    // Recomputes `first` and `last` from `node` up, until a node's stay as they were.
    fn refresh(&mut self, node: NodeId) {
        let mut at = Some(node);
        while let Some(node) = at {
            if !self.bound(node) {
                return;
            }
            at = self.nodes[node].parent;
        }
    }

    // Whether `first` or `last` changed.
    fn bound(&mut self, node: NodeId) -> bool {
        let (first, last) = match &self.nodes[node].kind {
            Kind::Leaf(items) => match (items.first(), items.last()) {
                (Some(first), Some(last)) => (first.at, last.at),
                _ => (0, 0),
            },
            Kind::Inner(children) => {
                let (a, z) = (&self.nodes[children[0]], &self.nodes[children[children.len() - 1]]);
                (a.origin + a.first, z.origin + z.last)
            }
        };
        let n = &mut self.nodes[node];
        let changed = (n.first, n.last) != (first, last);
        (n.first, n.last) = (first, last);
        changed
    }

    // Moves every pin past `q` by `delta`: a subtree wholly past it moves by its origin alone.
    fn shift(&mut self, node: NodeId, base: isize, q: isize, delta: isize) {
        let base = base + self.nodes[node].origin;
        match &mut self.nodes[node].kind {
            Kind::Leaf(items) => {
                for item in items.iter_mut().filter(|item| base + item.at > q) {
                    item.at += delta;
                }
            }
            Kind::Inner(children) => {
                for c in children.clone() {
                    let child = &mut self.nodes[c];
                    if base + child.origin + child.first > q {
                        child.origin += delta;
                    } else if base + child.origin + child.last > q {
                        self.shift(c, base, q, delta);
                    }
                }
            }
        }
        self.bound(node);
    }

    // Where the pins with `from <= offset < to` sit, in order: their leaf, their place in it, and
    // where the leaf's offsets count from.
    fn slots(&self, node: NodeId, base: isize, from: isize, to: isize, out: &mut Vec<(NodeId, usize, isize)>) {
        let n = &self.nodes[node];
        let base = base + n.origin;
        match &n.kind {
            Kind::Leaf(items) => out.extend(
                items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| from <= base + item.at && base + item.at < to)
                    .map(|(i, _)| (node, i, base)),
            ),
            Kind::Inner(children) => {
                for &c in children {
                    let child = &self.nodes[c];
                    let (first, last) = (base + child.origin + child.first, base + child.origin + child.last);
                    if first >= to {
                        break;
                    }
                    if last >= from {
                        self.slots(c, base, from, to, out);
                    }
                }
            }
        }
    }

    // The pins with `from <= offset < to`, in order, with their offsets.
    fn collect(&self, node: NodeId, base: isize, from: isize, to: isize, out: &mut Vec<(PinId, isize)>) {
        let n = &self.nodes[node];
        let base = base + n.origin;
        match &n.kind {
            Kind::Leaf(items) => out.extend(
                items
                    .iter()
                    .map(|item| (item.id, base + item.at))
                    .filter(|&(_, at)| from <= at && at < to),
            ),
            Kind::Inner(children) => {
                for &c in children {
                    let child = &self.nodes[c];
                    let (first, last) = (base + child.origin + child.first, base + child.origin + child.last);
                    if first >= to {
                        break;
                    }
                    if last >= from {
                        self.collect(c, base, from, to, out);
                    }
                }
            }
        }
    }
}

// `list` cut into the fewest runs of at most three quarters of MAX, as even as they go.
fn even<T>(list: &[T]) -> Vec<&[T]> {
    if list.is_empty() {
        return vec![list];
    }
    let count = list.len().div_ceil(MAX * 3 / 4);
    let (size, extra) = (list.len() / count, list.len() % count);
    let mut out = Vec::with_capacity(count);
    let mut at = 0;
    for i in 0..count {
        let len = size + usize::from(i < extra);
        out.push(&list[at..at + len]);
        at += len;
    }
    out
}

#[cfg(test)]
#[path = "tests/pins.rs"]
mod tests;
