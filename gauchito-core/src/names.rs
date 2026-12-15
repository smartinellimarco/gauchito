use crate::splice::Gravity;

// A byte of the text has one name for ever: the op that put it in, which of that op's texts it is
// in, and its offset there. Everything an op says, and every position that holds on to the text, is
// said with such names. `O` is how the op itself is named: by its version inside a replica, where
// the names are short and ordered by arrival, and by its id on the wire, where they must mean the
// same to every replica. The shapes are the same and `map` is the one way from one to the other.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Insert<O> {
    pub(crate) op: O,
    pub(crate) cut: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Byte<O> {
    pub(crate) insert: Insert<O>,
    pub(crate) at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run<O> {
    pub(crate) from: Byte<O>,
    pub(crate) len: usize,
}

// One splice of a batch as an op says it: the runs it removed and the byte its text goes after.
// The text itself travels beside the cut and lives in the ropes, never here.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Cut<O> {
    pub(crate) after: Option<Byte<O>>,
    pub(crate) removed: Vec<Run<O>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Did<O> {
    Edit(Vec<Cut<O>>),
    Undo(Vec<O>),
}

// Where a position holds on: to the byte before it, to the byte after it, or to an end of the
// text, which has no byte on that side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor<O> {
    Start,
    End,
    After(Byte<O>),
    Before(Byte<O>),
}

impl<O: Copy> Byte<O> {
    pub(crate) fn map<P>(self, name: impl Fn(O) -> P) -> Byte<P> {
        Byte { insert: Insert { op: name(self.insert.op), cut: self.insert.cut }, at: self.at }
    }
}

impl<O: Copy> Cut<O> {
    pub(crate) fn map<P>(&self, name: impl Fn(O) -> P) -> Cut<P> {
        let mut removed = Vec::new();

        for run in &self.removed {
            removed.push(Run { from: run.from.map(&name), len: run.len });
        }

        Cut { after: self.after.map(|byte| byte.map(&name)), removed }
    }
}

impl<O: Copy> Did<O> {
    pub(crate) fn map<P>(&self, name: impl Fn(O) -> P) -> Did<P> {
        match self {
            Did::Edit(cuts) => Did::Edit(cuts.iter().map(|cut| cut.map(&name)).collect()),
            Did::Undo(ops) => Did::Undo(ops.iter().map(|&op| name(op)).collect()),
        }
    }
}

impl<O: Copy> Anchor<O> {
    pub(crate) fn map<P>(self, name: impl Fn(O) -> P) -> Anchor<P> {
        match self {
            Anchor::Start => Anchor::Start,
            Anchor::End => Anchor::End,
            Anchor::After(byte) => Anchor::After(byte.map(name)),
            Anchor::Before(byte) => Anchor::Before(byte.map(name)),
        }
    }

    pub(crate) fn gravity(self) -> Gravity {
        match self {
            Anchor::Start | Anchor::After(_) => Gravity::Left,
            Anchor::End | Anchor::Before(_) => Gravity::Right,
        }
    }
}
