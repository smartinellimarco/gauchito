use super::{Seq, Width};

struct Item(usize, usize);

impl Width for Item {
    fn width(&self) -> [usize; 3] {
        [self.0, self.1, 1]
    }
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
    let mut list: Vec<(usize, [usize; 3])> = Vec::new();

    for step in 0..5_000 {
        let width = [next(4), next(3), 1];

        match next(4) {
            0 if !list.is_empty() => {
                let k = next(list.len());
                let id = seq.insert_after(list[k].0, Item(width[0], width[1]));

                list.insert(k + 1, (id, width));
            }
            1 if !list.is_empty() => {
                let k = next(list.len());
                let id = list[k].0;

                seq.update(id, |item| *item = Item(width[0], width[1]));
                list[k].1 = width;
            }
            _ => {
                let k = next(list.len() + 1);
                let at = list.get(k).map(|&(id, _)| id);
                let id = seq.insert_before(at, Item(width[0], width[1]));

                list.insert(k, (id, width));
            }
        }

        let ids: Vec<usize> = list.iter().map(|&(id, _)| id).collect();

        assert_eq!(seq.ids(), ids, "order after step {step}");

        let mut at = [0, 0, 0];

        for (k, &(id, w)) in list.iter().enumerate() {
            assert_eq!(seq.offset(id), at, "offset after step {step}");
            assert_eq!(seq.next(id), list.get(k + 1).map(|&(id, _)| id), "next after step {step}");
            assert_eq!(seq.before(Some(id)), k.checked_sub(1).map(|k| list[k].0), "before after step {step}");
            at[0] += w[0];
            at[1] += w[1];
            at[2] += w[2];
        }

        assert_eq!(seq.width(), at, "width after step {step}");
        assert_eq!(seq.first(), ids.first().copied(), "first after step {step}");
        assert_eq!(seq.before(None), ids.last().copied(), "last after step {step}");

        let pos = next(at[0] + 1);
        let mut before = 0;
        let want = list.iter().find_map(|&(id, w)| {
            let hit = (pos < before + w[0]).then_some((id, pos - before));

            before += w[0];

            hit
        });

        assert_eq!(seq.find(pos), want, "find {pos} after step {step}");
    }
}
