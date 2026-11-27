use crate::pins::Pins;
use crate::splice::{Author, Gravity, Splice};

#[test]
fn add_and_resolve() {
    let mut t = Pins::new();
    let a = t.add(5, Gravity::Right);
    let b = t.add(10, Gravity::Right);

    assert_eq!(t.offset(&a), 5);
    assert_eq!(t.offset(&b), 10);
    assert_eq!(t.len(), 2);
}

#[test]
fn set_offset_mutates_in_place() {
    let mut t = Pins::new();
    let a = t.add(5, Gravity::Right);

    t.set_offset(&a, 42);

    assert_eq!(t.offset(&a), 42);
}

#[test]
fn apply_splice_insert_shifts_after_point() {
    let mut t = Pins::new();
    let before = t.add(2, Gravity::Right);
    let after = t.add(8, Gravity::Right);

    t.apply(&Splice::new(5, 5, "XX".into()), None);

    assert_eq!(t.offset(&before), 2);
    assert_eq!(t.offset(&after), 10);
}

#[test]
fn apply_splice_delete_clamps_and_shifts() {
    let mut t = Pins::new();
    let outside = t.add(2, Gravity::Right);
    let inside = t.add(7, Gravity::Right);
    let after = t.add(10, Gravity::Right);

    t.apply(&Splice::new(5, 8, String::new()), None);

    assert_eq!(t.offset(&outside), 2);
    assert_eq!(t.offset(&inside), 5);
    assert_eq!(t.offset(&after), 7);
}

#[test]
fn inverse_splice_undoes_anchor_movement() {
    use ropey::Rope;

    let mut text = Rope::from_str("abcdef");

    let mut t = Pins::new();
    let id = t.add(3, Gravity::Right);

    let splice = Splice::new(1, 1, "ZZ".into());
    let inverse = splice.apply(&mut text);

    t.apply(&splice, None);
    assert_eq!(t.offset(&id), 5);

    t.apply(&inverse, None);
    assert_eq!(t.offset(&id), 3);
}

#[test]
fn apply_leaves_pins_before_splice_untouched() {
    let mut t = Pins::new();
    let p0 = t.add(0, Gravity::Right);
    let p3 = t.add(3, Gravity::Right);
    let p5 = t.add(5, Gravity::Right);

    t.apply(&Splice::new(10, 10, "ABCDE".into()), None);

    assert_eq!(t.offset(&p0), 0);
    assert_eq!(t.offset(&p3), 3);
    assert_eq!(t.offset(&p5), 5);
}

#[test]
fn pins_in_returns_offsets_in_range() {
    let mut t = Pins::new();
    let a = t.add(0, Gravity::Right);
    let b = t.add(5, Gravity::Right);
    let c = t.add(10, Gravity::Right);
    let d = t.add(20, Gravity::Right);

    let got: Vec<_> = t.pins_in(5, 15).collect();
    assert_eq!(got, vec![b.id(), c.id()]);
    assert!(!got.contains(&a.id()));
    assert!(!got.contains(&d.id()));
}

#[test]
fn pins_in_is_half_open() {
    let mut t = Pins::new();
    let a = t.add(5, Gravity::Right);
    let _b = t.add(10, Gravity::Right);

    let got: Vec<_> = t.pins_in(5, 10).collect();
    assert_eq!(got, vec![a.id()]);
}

#[test]
fn mixed_gravity_inside_splice_rebuckets() {
    let mut t = Pins::new();
    let right_at_3 = t.add(3, Gravity::Right);
    let left_at_5 = t.add(5, Gravity::Left);
    let right_at_7 = t.add(7, Gravity::Right);
    let left_at_9 = t.add(9, Gravity::Left);

    t.apply(&Splice::new(2, 10, "X".into()), None);

    assert_eq!(t.offset(&left_at_5), 2);
    assert_eq!(t.offset(&left_at_9), 2);
    assert_eq!(t.offset(&right_at_3), 3);
    assert_eq!(t.offset(&right_at_7), 3);

    use std::collections::HashSet;
    let lefts: HashSet<_> = t.pins_in(2, 3).collect();
    assert_eq!(lefts, HashSet::from([left_at_5.id(), left_at_9.id()]));

    let rights: HashSet<_> = t.pins_in(3, 4).collect();
    assert_eq!(rights, HashSet::from([right_at_3.id(), right_at_7.id()]));
}

#[test]
fn dropping_a_pin_keeps_the_index_consistent() {
    let mut t = Pins::new();
    let a = t.add(5, Gravity::Right);
    let b = t.add(10, Gravity::Right);
    let c = t.add(15, Gravity::Right);

    drop(b);

    let got: Vec<_> = t.pins_in(0, 100).collect();
    assert_eq!(got, vec![a.id(), c.id()]);
    assert_eq!(t.len(), 2);
}

#[test]
fn set_offset_repositions_in_index() {
    let mut t = Pins::new();
    let a = t.add(5, Gravity::Right);
    let b = t.add(10, Gravity::Right);
    let c = t.add(15, Gravity::Right);

    t.set_offset(&b, 20);

    let got: Vec<_> = t.pins_in(0, 100).collect();
    assert_eq!(got, vec![a.id(), c.id(), b.id()]);
}

#[test]
fn apply_preserves_tail_order() {
    let mut t = Pins::new();
    let p15 = t.add(15, Gravity::Right);
    let p20 = t.add(20, Gravity::Right);
    let p25 = t.add(25, Gravity::Right);

    t.apply(&Splice::new(0, 10, "AB".into()), None);

    assert_eq!(t.offset(&p15), 7);
    assert_eq!(t.offset(&p20), 12);
    assert_eq!(t.offset(&p25), 17);

    let got: Vec<_> = t.pins_in(0, 100).collect();
    assert_eq!(got, vec![p15.id(), p20.id(), p25.id()]);
}

#[test]
fn two_cursors_at_one_spot_only_the_one_typing_moves() {
    let mut t = Pins::new();
    let (mine, theirs) = (Author::next(), Author::next());
    let my_cursor = t.add(5, Gravity::Author(mine));
    let their_cursor = t.add(5, Gravity::Author(theirs));

    t.apply(&Splice::new(5, 5, "XY".into()), Some(mine));

    assert_eq!((t.offset(&my_cursor), t.offset(&their_cursor)), (7, 5));
}

#[test]
fn author_pins_rebucket_by_who_made_the_edit() {
    let mut t = Pins::new();
    let me = Author::next();
    let cursor = t.add(5, Gravity::Author(me));
    let left = t.add(5, Gravity::Left);
    let right = t.add(5, Gravity::Right);

    t.apply(&Splice::new(5, 5, "XY".into()), None);
    assert_eq!(
        (t.offset(&cursor), t.offset(&left), t.offset(&right)),
        (5, 5, 7)
    );

    t.apply(&Splice::new(5, 5, "Z".into()), Some(me));
    assert_eq!(
        (t.offset(&cursor), t.offset(&left), t.offset(&right)),
        (6, 5, 8)
    );

    drop(cursor);
    drop(left);
    drop(right);
    assert!(t.is_empty());
    assert_eq!(t.pins_in(0, 100).count(), 0);
}

// The table against a sorted list that runs phi on every pin, through enough pins to grow and
// shrink the tree several levels.
#[test]
fn the_tree_agrees_with_a_sorted_list() {
    use crate::splice::phi;

    let mut seed = 0x9e3779b97f4a7c15_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let authors = [Author::next(), Author::next()];
    let gravities = [
        Gravity::Left,
        Gravity::Right,
        Gravity::Author(authors[0]),
        Gravity::Author(authors[1]),
    ];

    let mut t = Pins::new();
    let mut held = Vec::new();
    let mut model: Vec<(usize, usize, Gravity)> = Vec::new();
    let mut len = 10_000;
    for step in 0..8_000 {
        match next(10) {
            0..=2 => {
                let (at, gravity) = (next(len + 1), gravities[next(4)]);
                let pin = t.add(at, gravity);
                let i = model.partition_point(|&(_, o, _)| o <= at);
                model.insert(i, (pin.id().0, at, gravity));
                held.push(pin);
            }
            3 => {
                // Small batches go in pin by pin; one an eighth of the tree rebuilds it, kept to small
                // trees so the list doesn't double on every batch.
                let size = if next(4) == 0 && held.len() < 3_000 { held.len() / 8 + 1 + next(8) } else { next(8) };
                let batch: Vec<_> = (0..size).map(|_| (next(len + 1), gravities[next(4)])).collect();
                for (pin, &(at, gravity)) in t.add_many(&batch).into_iter().zip(&batch) {
                    let i = model.partition_point(|&(_, o, _)| o <= at);
                    model.insert(i, (pin.id().0, at, gravity));
                    held.push(pin);
                }
            }
            4 | 5 if !held.is_empty() => {
                let pin = held.swap_remove(next(held.len()));
                model.retain(|&(id, _, _)| id != pin.id().0);
            }
            6 if !held.is_empty() => {
                let pin = &held[next(held.len())];
                let at = next(len + 1);
                if t.offset(pin) != at {
                    t.set_offset(pin, at);
                    let i = model.iter().position(|&(id, _, _)| id == pin.id().0).unwrap();
                    let (id, _, gravity) = model.remove(i);
                    let i = model.partition_point(|&(_, o, _)| o <= at);
                    model.insert(i, (id, at, gravity));
                }
            }
            _ => {
                let p = next(len + 1);
                let q = p + next((len - p).min(50) + 1);
                let s = Splice::new(p, q, "x".repeat(next(40)));
                let by = [None, Some(authors[0]), Some(authors[1])][next(3)];
                t.apply(&s, by);
                for entry in &mut model {
                    entry.1 = phi(&s, by, entry.1, entry.2);
                }
                model.sort_by_key(|&(_, o, _)| o);
                len = len - (q - p) + s.text().len();
            }
        }
        if step % 97 == 0 || step == 7_999 {
            let got: Vec<_> = t.pins_in(0, usize::MAX).map(|id| id.0).collect();
            let want: Vec<_> = model.iter().map(|&(id, _, _)| id).collect();
            assert_eq!(got, want, "order after step {step}");
            let offsets: std::collections::HashMap<_, _> = model.iter().map(|&(id, o, _)| (id, o)).collect();
            for pin in &held {
                assert_eq!(t.offset(pin), offsets[&pin.id().0], "offset after step {step}");
            }
            assert_eq!(t.len(), held.len());
        }
    }
    drop(held);
    assert!(t.is_empty());
    assert_eq!(t.pins_in(0, usize::MAX).count(), 0);
}

// Pairs against counting by hand, while edits move their ends, splits move their leaves, and
// drops take them out.
#[test]
fn crossing_finds_every_pair_around_a_position() {
    let mut seed = 0x2545f4914f6cdd1d_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let gravities = [Gravity::Left, Gravity::Right];

    let mut t = Pins::new();
    let mut loose = Vec::new();
    let mut pairs = Vec::new();
    let mut len = 5_000;
    for step in 0..4_000 {
        match next(10) {
            0..=2 => {
                let count = if next(5) == 0 && pairs.len() < 400 { pairs.len() / 8 + 1 } else { 1 };
                let mut ends = Vec::new();
                for _ in 0..count {
                    let a = next(len + 1);
                    let b = (a + [next(5), next(200), next(len)][next(3)]).min(len);
                    ends.push((a, gravities[next(2)]));
                    ends.push((b, gravities[next(2)]));
                }
                let mut made = t.add_many(&ends).into_iter();
                while let (Some(start), Some(end)) = (made.next(), made.next()) {
                    t.pair(&start, &end);
                    pairs.push((start, end));
                }
            }
            3 | 4 => loose.push(t.add(next(len + 1), gravities[next(2)])),
            5 if !pairs.is_empty() => drop(pairs.swap_remove(next(pairs.len()))),
            // Half the pairs at once, enough to rebuild the tree.
            9 if next(8) == 0 && pairs.len() > 16 => {
                let keep = pairs.len() / 2;
                pairs.truncate(keep);
            }
            6 if !loose.is_empty() => drop(loose.swap_remove(next(loose.len()))),
            7 if !pairs.is_empty() => {
                let (start, end) = &pairs[next(pairs.len())];
                t.set_offset([start, end][next(2)], next(len + 1));
            }
            _ => {
                let p = next(len + 1);
                let q = p + next((len - p).min(80) + 1);
                let s = Splice::new(p, q, "x".repeat(next(60)));
                t.apply(&s, None);
                len = len - (q - p) + s.text().len();
            }
        }
        if step % 97 == 0 {
            for _ in 0..8 {
                let at = next(len + 2);
                let mut got: Vec<_> = t.crossing(at).into_iter().map(|(s, e)| (s.0, e.0)).collect();
                let mut want: Vec<_> = pairs
                    .iter()
                    .filter(|(s, e)| t.offset(s) < at && at < t.offset(e))
                    .map(|(s, e)| (s.id().0, e.id().0))
                    .collect();
                got.sort();
                want.sort();
                assert_eq!(got, want, "crossing {at} after step {step}");
            }
        }
    }
}

// Every node but the root holds MIN to MAX entries and every leaf sits at one depth; returns it.
fn shape(t: &Pins, node: super::NodeId) -> usize {
    let n = &t.nodes[node];
    let size = t.size(node);
    if node != t.root {
        assert!((super::MIN..=super::MAX).contains(&size), "a node holds {size}");
    }
    match &n.kind {
        super::Kind::Leaf(_) => 0,
        super::Kind::Inner(children) => {
            let depths: Vec<_> = children.iter().map(|&c| shape(t, c)).collect();
            assert!(depths.windows(2).all(|d| d[0] == d[1]), "leaves at one depth");
            depths[0] + 1
        }
    }
}

#[test]
fn a_tree_that_shrinks_stays_as_shallow_as_one_built_small() {
    let mut t = Pins::new();
    let ends: Vec<_> = (0..20_000).map(|i| (i * 3, Gravity::Right)).collect();
    let mut pins = t.add_many(&ends);
    shape(&t, t.root);
    let mut pairs = Vec::new();
    for i in (0..pins.len()).rev().step_by(7) {
        let start = t.add(i, Gravity::Right);
        let end = t.add(i * 2 + 500, Gravity::Left);
        t.pair(&start, &end);
        pairs.push((start, end));
    }
    let tall = shape(&t, t.root);

    let mut seed = 7_u64;
    while pins.len() > 50 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        pins.swap_remove((seed >> 33) as usize % pins.len());
        if pins.len().is_multiple_of(3) {
            pairs.pop();
        }
    }
    pairs.truncate(5);
    t.apply(&Splice::new(0, 0, "x".into()), None);

    let small = shape(&t, t.root);
    assert!(small < tall, "depth {small} after shrinking from {tall}");
    for at in (0..70_000).step_by(997) {
        let mut got: Vec<_> = t.crossing(at).into_iter().map(|(s, e)| (s.0, e.0)).collect();
        let mut want: Vec<_> = pairs
            .iter()
            .filter(|(s, e)| t.offset(s) < at && at < t.offset(e))
            .map(|(s, e)| (s.id().0, e.id().0))
            .collect();
        got.sort();
        want.sort();
        assert_eq!(got, want, "crossing {at}");
    }
}


