use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Vector(BTreeMap<u64, u64>);

pub(crate) struct NotAVector;

impl Vector {
    pub(crate) fn count(&self, replica: u64) -> u64 {
        self.0.get(&replica).copied().unwrap_or(0)
    }

    pub(crate) fn add(&mut self, replica: u64) {
        *self.0.entry(replica).or_insert(0) += 1;
    }
}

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

impl FromStr for Vector {
    type Err = NotAVector;

    fn from_str(text: &str) -> Result<Vector, NotAVector> {
        let mut counts = BTreeMap::new();

        for part in text.split_whitespace() {
            let (replica, count) = part.split_once(':').ok_or(NotAVector)?;
            let replica = u64::from_str_radix(replica, 16).map_err(|_| NotAVector)?;
            let count: u64 = count.parse().map_err(|_| NotAVector)?;

            if count == 0 || counts.insert(replica, count).is_some() {
                return Err(NotAVector);
            }
        }

        Ok(Vector(counts))
    }
}

#[cfg(test)]
#[path = "tests/vector.rs"]
mod tests;
