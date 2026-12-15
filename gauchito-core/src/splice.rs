#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gravity {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub from: usize,
    pub removed: String,
    pub new_to: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    p: usize,
    q: usize,
    text: String,
}

impl Splice {
    pub fn new(p: usize, q: usize, text: String) -> Self {
        assert!(p <= q, "Splice::new: p ({p}) must be <= q ({q})");

        Self { p, q, text }
    }

    pub fn p(&self) -> usize {
        self.p
    }

    pub fn q(&self) -> usize {
        self.q
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_identity(&self) -> bool {
        self.p == self.q && self.text.is_empty()
    }
}

#[cfg(test)]
#[path = "tests/splice.rs"]
mod tests;
