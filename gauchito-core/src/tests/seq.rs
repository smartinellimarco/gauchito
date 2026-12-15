use std::ops::{Add, Sub};

use super::{Measured, Seq};

struct Item(usize, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sum(usize, usize);

impl Add for Sum {
    type Output = Sum;

    fn add(self, other: Sum) -> Sum {
        Sum(self.0 + other.0, self.1 + other.1)
    }
}

impl Sub for Sum {
    type Output = Sum;

    fn sub(self, other: Sum) -> Sum {
        Sum(self.0 - other.0, self.1 - other.1)
    }
}

impl Measured for Item {
    type Sum = Sum;

    fn measure(&self) -> Sum {
        Sum(self.0, self.1)
    }
}

fn find(list: &[(usize, Sum)], pos: usize, along: impl Fn(&Sum) -> usize) -> Option<(usize, usize)> {
    let mut before = 0;

    for (id, width) in list {
        if pos < before + along(width) {
            return Some((*id, pos - before));
        }

        before += along(width);
    }

    None
}

#[test]
fn the_tree_agrees_with_a_list() {
    let mut seed = 0x9e3779b97f4a7c15_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;

        (seed % n as u64) as usize
    };
    let mut seq: Seq<Item> = Seq::new();
    let mut list: Vec<(usize, Sum)> = Vec::new();

    for step in 0..5_000 {
        let width = Sum(next(4), next(3));

        match next(4) {
            0 if !list.is_empty() => {
                let k = next(list.len());
                let id = seq.insert_before(seq.next(list[k].0), Item(width.0, width.1));

                list.insert(k + 1, (id, width));
            }
            1 if !list.is_empty() => {
                let k = next(list.len());
                let id = list[k].0;

                seq.update(id, |item| *item = Item(width.0, width.1));
                list[k].1 = width;
            }
            _ => {
                let k = next(list.len() + 1);
                let at = list.get(k).map(|&(id, _)| id);
                let id = seq.insert_before(at, Item(width.0, width.1));

                list.insert(k, (id, width));
            }
        }

        let ids: Vec<usize> = list.iter().map(|&(id, _)| id).collect();

        assert_eq!(seq.ids(), ids, "order after step {step}");

        let mut at = Sum::default();

        for (k, &(id, w)) in list.iter().enumerate() {
            assert_eq!(seq.offset(id), at, "offset after step {step}");
            assert_eq!(seq.next(id), list.get(k + 1).map(|&(id, _)| id), "next after step {step}");
            assert_eq!(seq.before(Some(id)), k.checked_sub(1).map(|k| list[k].0), "before after step {step}");
            at = at + w;
        }

        assert_eq!(seq.width(), at, "width after step {step}");
        assert_eq!(seq.first(), ids.first().copied(), "first after step {step}");
        assert_eq!(seq.before(None), ids.last().copied(), "last after step {step}");

        let (pos, other) = (next(at.0 + 1), next(at.1 + 1));

        assert_eq!(seq.find(pos, |sum| sum.0), find(&list, pos, |sum| sum.0), "find {pos} after step {step}");
        assert_eq!(seq.find(other, |sum| sum.1), find(&list, other, |sum| sum.1), "find {other} along the other sum");
    }
}
