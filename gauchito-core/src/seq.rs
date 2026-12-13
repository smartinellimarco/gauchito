const MAX: usize = 32;

pub(crate) type ItemId = usize;

type NodeId = usize;

pub(crate) trait Width {
    fn width(&self) -> [usize; 3];
}

enum Kind {
    Leaf(Vec<ItemId>),
    Inner(Vec<NodeId>),
}

struct Node {
    parent: Option<NodeId>,
    width: [usize; 3],
    kind: Kind,
}

impl Node {
    fn leaf() -> Self {
        Node { parent: None, width: [0, 0, 0], kind: Kind::Leaf(Vec::new()) }
    }
}

pub(crate) struct Shape {
    pub(crate) parent: Option<usize>,
    pub(crate) width: [usize; 3],
    pub(crate) leaf: bool,
    pub(crate) holds: Vec<usize>,
}

pub(crate) struct Seq<T> {
    items: Vec<T>,
    leaf_of: Vec<NodeId>,
    nodes: Vec<Node>,
    root: NodeId,
}

impl<T: Width> Seq<T> {
    pub(crate) fn new() -> Self {
        Seq { items: Vec::new(), leaf_of: Vec::new(), nodes: vec![Node::leaf()], root: 0 }
    }

    pub(crate) fn get(&self, id: ItemId) -> &T {
        &self.items[id]
    }

    pub(crate) fn width(&self) -> [usize; 3] {
        self.nodes[self.root].width
    }

    pub(crate) fn update(&mut self, id: ItemId, change: impl FnOnce(&mut T)) {
        let before = self.items[id].width();

        change(&mut self.items[id]);

        let after = self.items[id].width();

        self.grow(self.leaf_of[id], before, after);
    }

    pub(crate) fn insert_before(&mut self, at: Option<ItemId>, item: T) -> ItemId {
        let (leaf, i) = match at {
            Some(at) => (self.leaf_of[at], self.slot(at)),
            None => {
                let leaf = self.last_leaf();

                (leaf, self.leaf_items(leaf).len())
            }
        };

        self.put(leaf, i, item)
    }

    pub(crate) fn insert_after(&mut self, at: ItemId, item: T) -> ItemId {
        let leaf = self.leaf_of[at];
        let i = self.slot(at) + 1;

        self.put(leaf, i, item)
    }

    pub(crate) fn find(&self, pos: usize) -> Option<(ItemId, usize)> {
        let mut node = self.root;
        let mut pos = pos;

        loop {
            match &self.nodes[node].kind {
                Kind::Inner(children) => {
                    let mut next = None;

                    for &c in children {
                        if pos < self.nodes[c].width[0] {
                            next = Some(c);

                            break;
                        }

                        pos -= self.nodes[c].width[0];
                    }

                    node = next?;
                }
                Kind::Leaf(items) => {
                    for &id in items {
                        let width = self.items[id].width()[0];

                        if pos < width {
                            return Some((id, pos));
                        }

                        pos -= width;
                    }

                    return None;
                }
            }
        }
    }

    pub(crate) fn offset(&self, id: ItemId) -> [usize; 3] {
        let leaf = self.leaf_of[id];
        let mut at = [0, 0, 0];

        for &other in self.leaf_items(leaf) {
            if other == id {
                break;
            }

            add(&mut at, self.items[other].width());
        }

        let mut node = leaf;

        while let Some(parent) = self.nodes[node].parent {
            for &c in self.children(parent) {
                if c == node {
                    break;
                }

                add(&mut at, self.nodes[c].width);
            }

            node = parent;
        }

        at
    }

    pub(crate) fn next(&self, id: ItemId) -> Option<ItemId> {
        let leaf = self.leaf_of[id];
        let i = self.slot(id);

        if let Some(&next) = self.leaf_items(leaf).get(i + 1) {
            return Some(next);
        }

        let mut node = leaf;

        while let Some(parent) = self.nodes[node].parent {
            let children = self.children(parent);
            let k = children.iter().position(|&c| c == node).expect("a child is in its parent");

            if let Some(&sibling) = children.get(k + 1) {
                return Some(self.first_item(sibling));
            }

            node = parent;
        }

        None
    }

    pub(crate) fn first(&self) -> Option<ItemId> {
        let mut node = self.root;

        while let Kind::Inner(children) = &self.nodes[node].kind {
            node = children[0];
        }

        self.leaf_items(node).first().copied()
    }

    pub(crate) fn before(&self, at: Option<ItemId>) -> Option<ItemId> {
        let Some(at) = at else {
            return self.leaf_items(self.last_leaf()).last().copied();
        };

        let leaf = self.leaf_of[at];
        let i = self.slot(at);

        if i > 0 {
            return Some(self.leaf_items(leaf)[i - 1]);
        }

        let mut node = leaf;

        while let Some(parent) = self.nodes[node].parent {
            let children = self.children(parent);
            let k = children.iter().position(|&c| c == node).expect("a child is in its parent");

            if k > 0 {
                return Some(self.last_item(children[k - 1]));
            }

            node = parent;
        }

        None
    }

    pub(crate) fn shape(&self) -> (usize, Vec<Shape>) {
        let mut shapes = Vec::new();

        for node in &self.nodes {
            let (leaf, holds) = match &node.kind {
                Kind::Leaf(items) => (true, items.clone()),
                Kind::Inner(children) => (false, children.clone()),
            };

            shapes.push(Shape { parent: node.parent, width: node.width, leaf, holds });
        }

        (self.root, shapes)
    }

    pub(crate) fn ids(&self) -> Vec<ItemId> {
        let mut out = Vec::new();

        self.walk(self.root, &mut out);

        out
    }

    fn put(&mut self, leaf: NodeId, i: usize, item: T) -> ItemId {
        let id = self.items.len();
        let width = item.width();

        self.items.push(item);
        self.leaf_of.push(leaf);

        let Kind::Leaf(items) = &mut self.nodes[leaf].kind else { unreachable!("items live in leaves") };

        items.insert(i, id);

        let full = items.len() > MAX;

        self.grow(leaf, [0, 0, 0], width);

        if full {
            self.split(leaf);
        }

        id
    }

    fn grow(&mut self, node: NodeId, before: [usize; 3], after: [usize; 3]) {
        let mut at = Some(node);

        while let Some(node) = at {
            let width = &mut self.nodes[node].width;

            for k in 0..3 {
                width[k] = width[k] + after[k] - before[k];
            }

            at = self.nodes[node].parent;
        }
    }

    fn split(&mut self, node: NodeId) {
        let right_kind = match &mut self.nodes[node].kind {
            Kind::Leaf(items) => Kind::Leaf(items.split_off(items.len() / 2)),
            Kind::Inner(children) => Kind::Inner(children.split_off(children.len() / 2)),
        };

        let parent = match self.nodes[node].parent {
            Some(parent) => parent,
            None => {
                let root = self.nodes.len();

                self.nodes.push(Node { parent: None, width: self.nodes[node].width, kind: Kind::Inner(vec![node]) });
                self.nodes[node].parent = Some(root);
                self.root = root;

                root
            }
        };

        let sibling = self.nodes.len();
        let mut width = [0, 0, 0];

        match &right_kind {
            Kind::Leaf(items) => {
                for &id in items {
                    self.leaf_of[id] = sibling;
                    add(&mut width, self.items[id].width());
                }
            }
            Kind::Inner(children) => {
                for &c in children {
                    self.nodes[c].parent = Some(sibling);
                    add(&mut width, self.nodes[c].width);
                }
            }
        }

        self.nodes.push(Node { parent: Some(parent), width, kind: right_kind });

        for k in 0..3 {
            self.nodes[node].width[k] -= width[k];
        }

        let Kind::Inner(children) = &mut self.nodes[parent].kind else { unreachable!("a parent is inner") };
        let k = children.iter().position(|&c| c == node).expect("a child is in its parent");

        children.insert(k + 1, sibling);

        if children.len() > MAX {
            self.split(parent);
        }
    }

    fn slot(&self, id: ItemId) -> usize {
        self.leaf_items(self.leaf_of[id]).iter().position(|&other| other == id).expect("leaf_of mirrors the leaves")
    }

    fn leaf_items(&self, leaf: NodeId) -> &Vec<ItemId> {
        let Kind::Leaf(items) = &self.nodes[leaf].kind else { unreachable!("items live in leaves") };

        items
    }

    fn children(&self, node: NodeId) -> &Vec<NodeId> {
        let Kind::Inner(children) = &self.nodes[node].kind else { unreachable!("a parent is inner") };

        children
    }

    fn last_leaf(&self) -> NodeId {
        let mut node = self.root;

        while let Kind::Inner(children) = &self.nodes[node].kind {
            node = *children.last().expect("an inner node has children");
        }

        node
    }

    fn first_item(&self, node: NodeId) -> ItemId {
        match &self.nodes[node].kind {
            Kind::Leaf(items) => items[0],
            Kind::Inner(children) => self.first_item(children[0]),
        }
    }

    fn last_item(&self, node: NodeId) -> ItemId {
        match &self.nodes[node].kind {
            Kind::Leaf(items) => items[items.len() - 1],
            Kind::Inner(children) => self.last_item(children[children.len() - 1]),
        }
    }

    fn walk(&self, node: NodeId, out: &mut Vec<ItemId>) {
        match &self.nodes[node].kind {
            Kind::Leaf(items) => out.extend(items),
            Kind::Inner(children) => {
                for &c in children {
                    self.walk(c, out);
                }
            }
        }
    }
}

fn add(sum: &mut [usize; 3], width: [usize; 3]) {
    for k in 0..3 {
        sum[k] += width[k];
    }
}

#[cfg(test)]
#[path = "tests/seq.rs"]
mod tests;
