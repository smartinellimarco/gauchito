use std::ops::{Add, Sub};

const MAX: usize = 32;

pub(crate) type ItemId = usize;

type NodeId = usize;

// What an item weighs. The tree adds and subtracts these and never looks inside one: what is
// summed, and which part of the sum a search follows, is the item's to say (the measure of Hinze
// and Paterson, "Finger trees: a simple general-purpose data structure", 2006:
// https://www.staff.city.ac.uk/~ross/papers/FingerTree.html).
pub(crate) trait Measured {
    type Sum: Copy + Default + Add<Output = Self::Sum> + Sub<Output = Self::Sum>;

    fn measure(&self) -> Self::Sum;
}

enum Kind<T> {
    Item { item: T, before: Option<ItemId>, after: Option<ItemId> },
    Inner(Vec<NodeId>),
}

struct Node<T: Measured> {
    parent: Option<NodeId>,
    sum: T::Sum,
    kind: Kind<T>,
}

pub(crate) struct Shape<S> {
    pub(crate) id: usize,
    pub(crate) parent: Option<usize>,
    pub(crate) sum: S,
    pub(crate) count: usize,
    pub(crate) leaf: bool,
    pub(crate) holds: Vec<usize>,
}

// A sequence that finds the item at a position and says where an item is, both in O(log n): a B+
// tree whose every node keeps the sum of what is under it, the order-statistic tree of CLRS 14.1.
// An item is a node like any other, with a parent and a sum, so each walk is written once.
// The items are also chained in order, the sequence set of a B+ tree (Comer, "The Ubiquitous
// B-Tree", 1979: https://doi.org/10.1145/356770.356776), so a step to a neighbour never climbs.
// Nothing is ever removed: an item's id stays good for ever, and no node ever merges.
pub(crate) struct Seq<T: Measured> {
    nodes: Vec<Node<T>>,
    root: NodeId,
    first: Option<ItemId>,
    last: Option<ItemId>,
}

impl<T: Measured> Seq<T> {
    pub(crate) fn new() -> Self {
        let root = Node { parent: None, sum: T::Sum::default(), kind: Kind::Inner(Vec::new()) };

        Seq { nodes: vec![root], root: 0, first: None, last: None }
    }

    pub(crate) fn get(&self, id: ItemId) -> &T {
        match &self.nodes[id].kind {
            Kind::Item { item, .. } => item,
            Kind::Inner(_) => unreachable!("an item's id names an item"),
        }
    }

    pub(crate) fn width(&self) -> T::Sum {
        self.nodes[self.root].sum
    }

    pub(crate) fn first(&self) -> Option<ItemId> {
        self.first
    }

    pub(crate) fn next(&self, id: ItemId) -> Option<ItemId> {
        match &self.nodes[id].kind {
            Kind::Item { after, .. } => *after,
            Kind::Inner(_) => unreachable!("an item's id names an item"),
        }
    }

    pub(crate) fn before(&self, at: Option<ItemId>) -> Option<ItemId> {
        let Some(at) = at else { return self.last };

        match &self.nodes[at].kind {
            Kind::Item { before, .. } => *before,
            Kind::Inner(_) => unreachable!("an item's id names an item"),
        }
    }

    // Every item in order, read off the tree and not off the chain: following the chain loads one
    // item to learn the next, where the lists of the tree name many at once.
    pub(crate) fn ids(&self) -> Vec<ItemId> {
        let mut out = Vec::new();

        self.walk(self.root, &mut out);

        out
    }

    pub(crate) fn update(&mut self, id: ItemId, change: impl FnOnce(&mut T)) {
        let was = self.nodes[id].sum;
        let Kind::Item { item, .. } = &mut self.nodes[id].kind else { unreachable!("an item's id names an item") };

        change(item);

        let now = item.measure();

        self.grow(Some(id), was, now);
    }

    pub(crate) fn insert_before(&mut self, at: Option<ItemId>, item: T) -> ItemId {
        let id = self.nodes.len();
        let sum = item.measure();
        let before = self.before(at);
        let parent = match at.or(self.last) {
            Some(neighbour) => self.nodes[neighbour].parent.expect("an item is in a node"),
            None => self.root,
        };
        let slot = match at {
            Some(at) => self.slot(parent, at),
            None => self.children(parent).len(),
        };

        self.nodes.push(Node {
            parent: Some(parent),
            sum: T::Sum::default(),
            kind: Kind::Item { item, before, after: at },
        });
        self.chain(before, Some(id));
        self.chain(Some(id), at);
        self.children_mut(parent).insert(slot, id);
        self.grow(Some(id), T::Sum::default(), sum);

        if self.children(parent).len() > MAX {
            self.split(parent);
        }

        id
    }

    // The search of an order-statistic tree, OS-SELECT: go down into the child that holds the
    // position, leaving behind the sum of the ones before it. `along` says which part of a sum is
    // the position: the same tree can be searched along any of them.
    pub(crate) fn find(&self, pos: usize, along: impl Fn(&T::Sum) -> usize) -> Option<(ItemId, usize)> {
        let mut node = self.root;
        let mut pos = pos;

        while let Kind::Inner(children) = &self.nodes[node].kind {
            let mut holder = None;

            for &child in children {
                let width = along(&self.nodes[child].sum);

                if pos < width {
                    holder = Some(child);

                    break;
                }

                pos -= width;
            }

            node = holder?;
        }

        Some((node, pos))
    }

    // Its inverse, OS-RANK: go up from the item, adding the sum of every sibling before it.
    pub(crate) fn offset(&self, id: ItemId) -> T::Sum {
        let mut at = T::Sum::default();
        let mut node = id;

        while let Some(parent) = self.nodes[node].parent {
            for &child in self.children(parent) {
                if child == node {
                    break;
                }

                at = at + self.nodes[child].sum;
            }

            node = parent;
        }

        at
    }

    pub(crate) fn shape(&self) -> (usize, Vec<Shape<T::Sum>>) {
        let mut shapes = Vec::new();

        for (id, node) in self.nodes.iter().enumerate() {
            let Kind::Inner(children) = &node.kind else { continue };
            let (count, leaf) = (self.count(id), self.holds_items(id));

            shapes.push(Shape { id, parent: node.parent, sum: node.sum, count, leaf, holds: children.clone() });
        }

        (self.root, shapes)
    }

    fn walk(&self, node: NodeId, out: &mut Vec<ItemId>) {
        let children = self.children(node);

        if self.holds_items(node) {
            out.extend(children);

            return;
        }

        for &child in children {
            self.walk(child, out);
        }
    }

    fn holds_items(&self, node: NodeId) -> bool {
        self.children(node).first().is_none_or(|&child| matches!(self.nodes[child].kind, Kind::Item { .. }))
    }

    fn count(&self, node: NodeId) -> usize {
        match &self.nodes[node].kind {
            Kind::Item { .. } => 1,
            Kind::Inner(children) => children.iter().map(|&child| self.count(child)).sum(),
        }
    }

    fn chain(&mut self, left: Option<ItemId>, right: Option<ItemId>) {
        match left {
            Some(left) => {
                let Kind::Item { after, .. } = &mut self.nodes[left].kind else {
                    unreachable!("an item's id names an item")
                };

                *after = right;
            }
            None => self.first = right,
        }

        match right {
            Some(right) => {
                let Kind::Item { before, .. } = &mut self.nodes[right].kind else {
                    unreachable!("an item's id names an item")
                };

                *before = left;
            }
            None => self.last = left,
        }
    }

    fn grow(&mut self, from: Option<NodeId>, was: T::Sum, now: T::Sum) {
        let mut at = from;

        while let Some(node) = at {
            self.nodes[node].sum = self.nodes[node].sum + now - was;
            at = self.nodes[node].parent;
        }
    }

    fn split(&mut self, node: NodeId) {
        let parent = match self.nodes[node].parent {
            Some(parent) => parent,
            None => self.raise(),
        };
        let sibling = self.nodes.len();
        let children = self.children_mut(node);
        let moved = children.split_off(children.len() / 2);
        let mut sum = T::Sum::default();

        for &child in &moved {
            self.nodes[child].parent = Some(sibling);
            sum = sum + self.nodes[child].sum;
        }

        self.nodes[node].sum = self.nodes[node].sum - sum;
        self.nodes.push(Node { parent: Some(parent), sum, kind: Kind::Inner(moved) });

        let slot = self.slot(parent, node) + 1;

        self.children_mut(parent).insert(slot, sibling);

        if self.children(parent).len() > MAX {
            self.split(parent);
        }
    }

    fn raise(&mut self) -> NodeId {
        let above = self.nodes.len();
        let below = self.root;

        self.nodes.push(Node { parent: None, sum: self.nodes[below].sum, kind: Kind::Inner(vec![below]) });
        self.nodes[below].parent = Some(above);
        self.root = above;

        above
    }

    fn slot(&self, parent: NodeId, child: NodeId) -> usize {
        self.children(parent).iter().position(|&other| other == child).expect("a child is in its parent")
    }

    fn children(&self, node: NodeId) -> &Vec<NodeId> {
        match &self.nodes[node].kind {
            Kind::Inner(children) => children,
            Kind::Item { .. } => unreachable!("a parent is not an item"),
        }
    }

    fn children_mut(&mut self, node: NodeId) -> &mut Vec<NodeId> {
        match &mut self.nodes[node].kind {
            Kind::Inner(children) => children,
            Kind::Item { .. } => unreachable!("a parent is not an item"),
        }
    }
}

#[cfg(test)]
#[path = "tests/seq.rs"]
mod tests;
