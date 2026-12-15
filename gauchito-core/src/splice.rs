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
    from: usize,
    to: usize,
    text: String,
}

impl Splice {
    pub fn new(from: usize, to: usize, text: String) -> Self {
        assert!(from <= to, "a splice ends at or after its start");

        Self { from, to, text }
    }

    pub fn from(&self) -> usize {
        self.from
    }

    pub fn to(&self) -> usize {
        self.to
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_identity(&self) -> bool {
        self.from == self.to && self.text.is_empty()
    }
}

#[cfg(test)]
#[path = "tests/splice.rs"]
mod tests;
