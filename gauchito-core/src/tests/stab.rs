use super::Stab;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        (self.0 % n as u64) as usize
    }
}

#[test]
fn a_window_finds_what_starts_before_it_and_reaches_in_and_what_starts_in_it() {
    let spans = [(1, 3), (3, 3), (2, 8), (6, 6), (6, 9)];
    let stab = Stab::new((0..spans.len()).collect(), |i| spans[i].0, |i| spans[i].1);
    let found = stab.find(|i| spans[i].0 < 3, |i| spans[i].0 <= 6, |i| spans[i].1 > 3);

    assert_eq!(found, [2, 1, 3, 4]);
}

#[test]
fn nothing_in_it_finds_nothing() {
    let stab: Stab<usize> = Stab::new(Vec::new(), |i| i, |i| i);

    assert_eq!(stab.find(|_| true, |_| true, |_| true), []);
}

#[test]
fn the_tree_agrees_with_a_plain_filter() {
    let mut rng = Rng(0x9e3779b97f4a7c15);

    for _ in 0..500 {
        let mut spans = Vec::new();

        for _ in 0..rng.below(70) {
            let start = rng.below(40);

            spans.push((start, start + rng.below(6)));
        }

        let stab = Stab::new((0..spans.len()).collect(), |i: usize| spans[i].0, |i| spans[i].1);

        for _ in 0..20 {
            let from = rng.below(45);
            let to = from + rng.below(10);
            let mut found = stab.find(|i| spans[i].0 < from, |i| spans[i].0 <= to, |i| spans[i].1 > from);
            let mut plain = Vec::new();

            for (i, &(start, end)) in spans.iter().enumerate() {
                if (start < from && end > from) || (from <= start && start <= to) {
                    plain.push(i);
                }
            }

            found.sort();

            assert_eq!(found, plain, "{spans:?} from {from} to {to}");
        }
    }
}
