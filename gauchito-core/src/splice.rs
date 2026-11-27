use std::sync::atomic::{AtomicUsize, Ordering};

use ropey::Rope;

static NEXT_AUTHOR: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Author(usize);

impl Author {
    pub fn next() -> Self {
        Author(NEXT_AUTHOR.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gravity {
    Left,
    Right,
    Author(Author),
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

    pub(crate) fn apply(&self, rope: &mut Rope) -> Splice {
        let mut removed = String::new();

        if self.q > self.p {
            removed = rope.slice(self.p..self.q).to_string();

            rope.remove(self.p..self.q);
        }

        if !self.text.is_empty() {
            rope.insert(self.p, &self.text);
        }

        Splice::new(self.p, self.p + self.text.len(), removed)
    }
}

pub fn phi(s: &Splice, by: Option<Author>, r: usize, gravity: Gravity) -> usize {
    let n = s.text.len();
    let o = s.q - s.p;

    if r < s.p {
        r
    } else if r <= s.q {
        let after = match gravity {
            Gravity::Left => false,
            Gravity::Right => true,
            Gravity::Author(author) => by == Some(author),
        };

        if after { s.p + n } else { s.p }
    } else if n >= o {
        r + (n - o)
    } else {
        r - (o - n)
    }
}

#[cfg(test)]
#[path = "tests/splice.rs"]
mod tests;
