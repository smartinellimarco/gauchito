// A static interval tree. The items sit sorted by where they start, under a tournament tree that
// keeps, for each stretch of them, the one that ends ends_last, so a search leaves out every stretch
// that ends too soon (CLRS 14.3, https://en.wikipedia.org/wiki/Interval_tree#Augmented_tree).
// It keeps the order and no keys: whoever asks says where an item starts and ends today.
pub(crate) struct Stab<T> {
    items: Vec<T>,
    ends_last: Vec<Option<usize>>,
    size: usize,
}

impl<T: Copy> Stab<T> {
    pub(crate) fn new<K: Ord>(items: Vec<T>, start: impl Fn(T) -> K, end: impl Fn(T) -> K) -> Self {
        let mut keyed: Vec<(K, T)> = items.into_iter().map(|item| (start(item), item)).collect();

        keyed.sort_by(|a, b| a.0.cmp(&b.0));

        let items: Vec<T> = keyed.into_iter().map(|(_, item)| item).collect();
        let ends: Vec<K> = items.iter().map(|&item| end(item)).collect();
        let size = items.len().next_power_of_two();
        let mut ends_last = vec![None; 2 * size];

        for i in 0..items.len() {
            ends_last[size + i] = Some(i);
        }

        for node in (1..size).rev() {
            ends_last[node] = match (ends_last[2 * node], ends_last[2 * node + 1]) {
                (Some(a), Some(b)) => Some(if ends[b] > ends[a] { b } else { a }),
                (a, b) => a.or(b),
            };
        }

        Stab { items, ends_last, size }
    }

    pub(crate) fn find(
        &self,
        starts_before: impl Fn(T) -> bool,
        starts_by: impl Fn(T) -> bool,
        reaches: impl Fn(T) -> bool,
    ) -> Vec<T> {
        let before = self.items.partition_point(|&item| starts_before(item));
        let by = self.items.partition_point(|&item| starts_by(item));
        let mut out = Vec::new();

        self.walk(1, 0, self.size, before, &reaches, &mut out);
        out.extend(&self.items[before..by]);

        out
    }

    fn walk(&self, node: usize, from: usize, to: usize, count: usize, reaches: &impl Fn(T) -> bool, out: &mut Vec<T>) {
        let Some(ends_last) = self.ends_last[node] else { return };

        if from >= count || !reaches(self.items[ends_last]) {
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

#[cfg(test)]
#[path = "tests/stab.rs"]
mod tests;
