use super::{Kind, MAX, MIN, NodeId, Tree};
use crate::pins::PinId;
use crate::splice::Gravity;

// Every node but the root holds MIN to MAX entries and every leaf sits at one depth; returns it.
fn shape(t: &Tree<PinId, Gravity>, node: NodeId) -> usize {
    let size = t.size(node);
    if node != t.root {
        assert!((MIN..=MAX).contains(&size), "a node holds {size}");
    }
    match &t.nodes[node].kind {
        Kind::Leaf(_) => 0,
        Kind::Inner(children) => {
            let depths: Vec<_> = children.iter().map(|&c| shape(t, c)).collect();
            assert!(depths.windows(2).all(|d| d[0] == d[1]), "leaves at one depth");
            depths[0] + 1
        }
    }
}

#[test]
fn a_tree_that_shrinks_stays_as_shallow_as_one_built_small() {
    let mut t: Tree<PinId, Gravity> = Tree::default();
    let mut next = 0;
    let mut id = || {
        next += 1;
        PinId(next)
    };
    let points: Vec<_> = (0..20_000).map(|i| (id(), i * 3, Gravity::Right)).collect();
    t.insert_many(&points);
    let mut points: Vec<PinId> = points.into_iter().map(|(id, _, _)| id).collect();
    shape(&t, t.root);
    let mut pairs = Vec::new();
    for i in (0..points.len()).rev().step_by(7) {
        let (start, end) = (id(), id());
        t.insert_many(&[(start, i, Gravity::Right)]);
        t.insert_many(&[(end, i * 2 + 500, Gravity::Left)]);
        t.pair(start, end);
        pairs.push((start, end));
    }
    let tall = shape(&t, t.root);

    let mut seed = 7_u64;
    while points.len() > 50 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let point = points.swap_remove((seed >> 33) as usize % points.len());
        t.remove_many(&[point]);
        if points.len().is_multiple_of(3)
            && let Some((start, end)) = pairs.pop()
        {
            t.remove_many(&[start, end]);
        }
    }
    let gone: Vec<PinId> = pairs.drain(pairs.len().min(5)..).flat_map(|(start, end)| [start, end]).collect();
    t.remove_many(&gone);
    t.edit(0, 0, 1, |at, gravity| if gravity == Gravity::Right { at + 1 } else { at });

    let small = shape(&t, t.root);
    assert!(small < tall, "depth {small} after shrinking from {tall}");
    for at in (0..70_000).step_by(997) {
        let mut got: Vec<_> = t.crossing(at).into_iter().map(|(s, e)| (s.0, e.0)).collect();
        let mut want: Vec<_> = pairs
            .iter()
            .filter(|&&(s, e)| t.offset(s) < at && at < t.offset(e))
            .map(|(s, e)| (s.0, e.0))
            .collect();
        got.sort();
        want.sort();
        assert_eq!(got, want, "crossing {at}");
    }
}
