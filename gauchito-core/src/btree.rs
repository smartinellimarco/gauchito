use std::collections::{HashMap, HashSet};
use std::hash::Hash;

const MAX: usize = 32;
const MIN: usize = MAX / 4;

type NodeId = usize;

struct Item<K, V> {
    id: K,
    at: isize,
    value: V,
}

enum Kind<K, V> {
    Leaf(Vec<Item<K, V>>),
    Inner(Vec<NodeId>),
}

struct Node<K, V> {
    parent: Option<NodeId>,
    origin: isize,
    first: isize,
    last: isize,
    cover: HashSet<K>,
    kind: Kind<K, V>,
}

impl<K, V> Node<K, V> {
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

struct Pair<K> {
    end: K,
    nodes: Vec<NodeId>,
}

pub struct Tree<K, V> {
    nodes: Vec<Node<K, V>>,
    free: Vec<NodeId>,
    root: NodeId,
    leaf_of: HashMap<K, NodeId>,
    pairs: HashMap<K, Pair<K>>,
    pair_of: HashMap<K, K>,
}

impl<K, V> Default for Tree<K, V> {
    fn default() -> Self {
        Tree {
            nodes: vec![Node::leaf()],
            free: Vec::new(),
            root: 0,
            leaf_of: HashMap::new(),
            pairs: HashMap::new(),
            pair_of: HashMap::new(),
        }
    }
}

impl<K: Copy + Eq + Hash + Ord, V: Copy> Tree<K, V> {
    pub fn insert_many(&mut self, points: &[(K, usize, V)]) {
        if points.len() * 16 < self.leaf_of.len() {
            for &(id, at, value) in points {
                self.insert(id, at as isize, value);
            }
        } else {
            let mut fresh: Vec<(isize, K, V)> = points.iter().map(|&(id, at, value)| (at as isize, id, value)).collect();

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
    }

    pub fn has(&self, id: K) -> bool {
        self.leaf_of.contains_key(&id)
    }

    pub fn offset(&self, id: K) -> usize {
        self.at(id) as usize
    }

    pub fn value(&self, id: K) -> V {
        self.item(self.leaf_of[&id], id).value
    }

    pub fn pair(&mut self, start: K, end: K) {
        self.pairs.insert(start, Pair { end, nodes: Vec::new() });
        self.pair_of.insert(start, start);
        self.pair_of.insert(end, start);
        self.recover(start);
    }

    pub fn pair_of(&self, id: K) -> Option<K> {
        self.pair_of.get(&id).copied()
    }

    pub fn crossing(&self, at: usize) -> Vec<(K, K)> {
        let at = isize::try_from(at).unwrap_or(isize::MAX);
        let (leaf, _) = self.route(at - 1);
        let mut starts: Vec<K> = Vec::new();
        let mut node = Some(leaf);

        while let Some(n) = node {
            starts.extend(&self.nodes[n].cover);
            node = self.nodes[n].parent;
        }

        if let Kind::Leaf(items) = &self.nodes[leaf].kind {
            starts.extend(items.iter().filter_map(|item| self.pair_of.get(&item.id)));
        }

        starts.sort();
        starts.dedup();

        starts
            .into_iter()
            .map(|start| (start, self.pairs[&start].end))
            .filter(|&(start, end)| self.at(start) < at && at < self.at(end))
            .collect()
    }

    pub fn edit(&mut self, p: usize, q: usize, delta: isize, land: impl Fn(usize, V) -> usize) {
        let (p, q) = (p as isize, q as isize);
        let mut slots = Vec::new();

        self.slots(self.root, 0, p, q + 1, &mut slots);

        if delta != 0 {
            self.shift(self.root, 0, q, delta);
        }

        let mut landed: Vec<(usize, Item<K, V>)> = slots
            .iter()
            .map(|&(leaf, i, base)| {
                let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("slots are in leaves") };
                let item = &items[i];
                let at = land((base + item.at) as usize, item.value);

                (at, Item { id: item.id, at: 0, value: item.value })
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

        moved.sort();
        moved.dedup();

        for start in moved {
            self.recover(start);
        }
    }

    pub fn move_many(&mut self, moves: &[(K, usize)]) {
        let moves: Vec<(K, usize)> = moves.iter().copied().filter(|(id, _)| self.leaf_of.contains_key(id)).collect();

        if moves.len() * 16 < self.leaf_of.len() {
            for (id, at) in moves {
                let value = self.remove(id);

                self.insert(id, at as isize, value);
                self.recover_pair_of(id);
            }

            return;
        }

        let to: HashMap<K, usize> = moves.into_iter().collect();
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

    pub fn in_range(&self, from: usize, to: usize) -> Vec<(K, usize)> {
        let mut found = Vec::new();
        let (from, to) = (isize::try_from(from), isize::try_from(to));

        self.collect(self.root, 0, from.unwrap_or(isize::MAX), to.unwrap_or(isize::MAX), &mut found);

        found.into_iter().map(|(id, at)| (id, at as usize)).collect()
    }

    pub fn remove_many(&mut self, ids: &[K]) {
        let starts: HashSet<K> = ids.iter().filter_map(|id| self.pair_of.get(id).copied()).collect();

        for start in starts {
            self.unpair(start);
        }

        if ids.len() * 16 < self.leaf_of.len() {
            for &id in ids {
                self.remove(id);
            }

            return;
        }

        let gone: HashSet<&K> = ids.iter().collect();
        let mut kept = Vec::new();

        self.walk(self.root, 0, &mut kept);
        kept.retain(|(_, id, _)| !gone.contains(id));
        self.rebuild(kept);
    }

    fn base(&self, node: NodeId) -> isize {
        let mut base = 0;
        let mut at = Some(node);

        while let Some(node) = at {
            base += self.nodes[node].origin;
            at = self.nodes[node].parent;
        }

        base
    }

    fn at(&self, id: K) -> isize {
        let leaf = self.leaf_of[&id];

        self.base(leaf) + self.item(leaf, id).at
    }

    fn unpair(&mut self, start: K) {
        self.uncover(start);

        let pair = self.pairs.remove(&start).expect("a pair is kept by its start");

        self.pair_of.remove(&start);
        self.pair_of.remove(&pair.end);
    }

    fn uncover(&mut self, start: K) {
        let pair = self.pairs.get_mut(&start).expect("a pair is kept by its start");

        for node in std::mem::take(&mut pair.nodes) {
            self.nodes[node].cover.remove(&start);
        }
    }

    fn recover_pair_of(&mut self, id: K) {
        if let Some(start) = self.pair_of.get(&id).copied() {
            self.recover(start);
        }
    }

    fn recover(&mut self, start: K) {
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

    fn covered(&self, start: K, end: K) -> Vec<NodeId> {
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

    fn path(&self, id: K) -> Vec<(NodeId, usize)> {
        let leaf = self.leaf_of[&id];
        let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("points live in leaves") };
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

    fn item(&self, leaf: NodeId, id: K) -> &Item<K, V> {
        let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("points live in leaves") };

        items.iter().find(|item| item.id == id).expect("leaf_of mirrors the leaves")
    }

    fn insert(&mut self, id: K, at: isize, value: V) {
        let (leaf, base) = self.route(at);
        let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("route ends on a leaf") };
        let i = items.iter().position(|item| base + item.at > at).unwrap_or(items.len());

        items.insert(i, Item { id, at: at - base, value });

        let full = items.len() > MAX;

        self.leaf_of.insert(id, leaf);
        self.refresh(leaf);

        if full {
            self.split(leaf);
        }
    }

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

    fn remove(&mut self, id: K) -> V {
        let leaf = self.leaf_of.remove(&id).expect("a point is in the tree until removed");
        let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("points live in leaves") };
        let i = items.iter().position(|item| item.id == id).expect("leaf_of mirrors the leaves");
        let value = items.remove(i).value;

        if items.is_empty() {
            self.detach(leaf);
        } else {
            self.refresh(leaf);
            self.rebalance(leaf);
        }

        value
    }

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

    fn merge(&mut self, left: NodeId, right: NodeId) {
        let right_cover = std::mem::take(&mut self.nodes[right].cover);
        let both: Vec<K> = right_cover.intersection(&self.nodes[left].cover).copied().collect();

        for start in &both {
            self.pairs.get_mut(start).expect("a pair is kept by its start").nodes.retain(|&n| n != right);
        }

        let one: Vec<K> = right_cover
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

        let cover = self.nodes[node].cover.clone();

        for &start in &cover {
            self.pairs.get_mut(&start).expect("a pair is kept by its start").nodes.push(sibling);
        }

        self.nodes[sibling].cover = cover;

        let here = |id: &K| self.leaf_of.get(id).is_some_and(|&leaf| leaf == node || leaf == sibling);
        let mut ends: Vec<K> = [node, sibling]
            .iter()
            .flat_map(|&n| match &self.nodes[n].kind {
                Kind::Leaf(items) => items.iter().filter_map(|item| self.pair_of.get(&item.id).copied()).collect(),
                Kind::Inner(_) => Vec::new(),
            })
            .filter(|start| !(here(start) && here(&self.pairs[start].end)))
            .collect();

        ends.sort();
        ends.dedup();

        for start in ends {
            self.recover(start);
        }

        if full {
            self.split(parent);
        }
    }

    fn walk(&self, node: NodeId, base: isize, out: &mut Vec<(isize, K, V)>) {
        let n = &self.nodes[node];
        let base = base + n.origin;

        match &n.kind {
            Kind::Leaf(items) => out.extend(items.iter().map(|item| (base + item.at, item.id, item.value))),
            Kind::Inner(children) => {
                for &c in children {
                    self.walk(c, base, out);
                }
            }
        }
    }

    fn build(&mut self, items: Vec<(isize, K, V)>) {
        self.nodes.clear();
        self.free.clear();
        self.leaf_of.clear();

        for pair in self.pairs.values_mut() {
            pair.nodes.clear();
        }

        let mut level = Vec::new();

        for chunk in even(&items) {
            let origin = chunk.first().map_or(0, |&(at, _, _)| at);
            let leaf = chunk.iter().map(|&(at, id, value)| Item { id, at: at - origin, value }).collect();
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

    fn rebuild(&mut self, items: Vec<(isize, K, V)>) {
        self.build(items);

        let starts: Vec<K> = self.pairs.keys().copied().collect();

        for start in starts {
            self.recover(start);
        }
    }

    fn alloc(&mut self, node: Node<K, V>) -> NodeId {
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

    fn refresh(&mut self, node: NodeId) {
        let mut at = Some(node);

        while let Some(node) = at {
            if !self.bound(node) {
                return;
            }

            at = self.nodes[node].parent;
        }
    }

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

    fn collect(&self, node: NodeId, base: isize, from: isize, to: isize, out: &mut Vec<(K, isize)>) {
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
#[path = "tests/btree.rs"]
mod tests;
