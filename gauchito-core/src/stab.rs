pub(crate) struct Stab<T> {
    items: Vec<T>,
    last: Vec<Option<usize>>,
    size: usize,
}

impl<T: Copy> Stab<T> {
    pub(crate) fn new<K: Ord>(items: Vec<T>, start: impl Fn(T) -> K, end: impl Fn(T) -> K) -> Self {
        let mut keyed: Vec<(K, T)> = items.into_iter().map(|item| (start(item), item)).collect();

        keyed.sort_by(|a, b| a.0.cmp(&b.0));

        let items: Vec<T> = keyed.into_iter().map(|(_, item)| item).collect();
        let ends: Vec<K> = items.iter().map(|&item| end(item)).collect();
        let size = items.len().next_power_of_two();
        let mut last = vec![None; 2 * size];

        for i in 0..items.len() {
            last[size + i] = Some(i);
        }

        for node in (1..size).rev() {
            last[node] = match (last[2 * node], last[2 * node + 1]) {
                (Some(a), Some(b)) => Some(if ends[b] > ends[a] { b } else { a }),
                (a, b) => a.or(b),
            };
        }

        Stab { items, last, size }
    }

    pub(crate) fn find(&self, starts_before: impl Fn(T) -> bool, reaches: impl Fn(T) -> bool) -> Vec<T> {
        let count = self.items.partition_point(|&item| starts_before(item));
        let mut out = Vec::new();

        self.walk(1, 0, self.size, count, &reaches, &mut out);

        out
    }

    fn walk(&self, node: usize, from: usize, to: usize, count: usize, reaches: &impl Fn(T) -> bool, out: &mut Vec<T>) {
        let Some(last) = self.last[node] else { return };

        if from >= count || !reaches(self.items[last]) {
            return;
        }

        if to - from == 1 {
            out.push(self.items[from]);

            return;
        }

        let mid = (from + to) / 2;

        self.walk(2 * node, from, mid, count, reaches, out);
        self.walk(2 * node + 1, mid, to, count, reaches, out);
    }
}
