use std::collections::BTreeMap;
use std::fmt;

// How many ops of each replica are here: a version vector (Parker et al., "Detection of Mutual
// Inconsistency in Distributed Systems", 1983: https://doi.org/10.1109/TSE.1983.236733).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Vector(BTreeMap<u64, u64>);

impl Vector {
    pub(crate) fn count(&self, replica: u64) -> u64 {
        self.0.get(&replica).copied().unwrap_or(0)
    }

    pub(crate) fn add(&mut self, replica: u64) {
        *self.0.entry(replica).or_insert(0) += 1;
    }

    pub(crate) fn beyond(&self, other: &Vector) -> u64 {
        let mut beyond = 0;

        for (replica, count) in &self.0 {
            beyond += count.saturating_sub(other.count(*replica));
        }

        beyond
    }
}

// The text of a vector is canonical, sorted by replica with no empty entry, so two equal vectors
// are two equal strings and a text that reads back as another is not a vector.
impl fmt::Display for Vector {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut first = true;

        for (replica, count) in &self.0 {
            if !first {
                write!(f, " ")?;
            }

            write!(f, "{replica:x}:{count}")?;
            first = false;
        }

        Ok(())
    }
}

impl Vector {
    pub(crate) fn parse(text: &str) -> Option<Vector> {
        let mut counts = BTreeMap::new();

        for part in text.split_whitespace() {
            let (replica, count) = part.split_once(':')?;
            let count: u64 = count.parse().ok()?;

            if count == 0 {
                return None;
            }

            counts.insert(u64::from_str_radix(replica, 16).ok()?, count);
        }

        let vector = Vector(counts);

        (vector.to_string() == text).then_some(vector)
    }
}

#[cfg(test)]
#[path = "tests/vector.rs"]
mod tests;
