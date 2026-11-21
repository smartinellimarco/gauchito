use crate::pins::PinId;

// A pin a change brings back, `at` bytes into the text of its insert. `version` and `landed` name the
// cut it came from: its batch, and where it landed once that batch was in. `left` is the side it
// takes of text put in at its spot, as its gravity says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Carried {
    pub(crate) pin: PinId,
    pub(crate) at: usize,
    pub(crate) version: u64,
    pub(crate) landed: usize,
    pub(crate) left: bool,
}

impl Carried {
    fn at(self, at: usize) -> Self {
        Carried { at, ..self }
    }
}

// A delete names the text it takes, so a change and its undo in a row cancel out.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    Retain(usize),
    Delete(String),
    Insert(String, Vec<Carried>),
}

// One splice of a change over the text it applies to: from `p`, `deleted` gives way to `inserted`,
// which brings back `pins`.
pub(crate) struct Part<'a> {
    pub(crate) p: usize,
    pub(crate) deleted: &'a str,
    pub(crate) inserted: &'a str,
    pub(crate) pins: Vec<Carried>,
}

// A change over a whole text read left to right, the form in which two changes compose and one
// moves past another. What follows the last op is kept. An insert of no text that carries pins puts
// them at a point.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Delta(Vec<Op>);

impl Delta {
    // `parts` in the order of the text, none overlapping.
    pub(crate) fn from_parts<'a>(parts: impl IntoIterator<Item = Part<'a>>) -> Self {
        let mut d = Delta::default();
        let mut at = 0;
        for part in parts {
            d.push(Op::Retain(part.p - at));
            d.push(Op::Insert(part.inserted.to_string(), part.pins));
            d.push(Op::Delete(part.deleted.to_string()));
            at = part.p + part.deleted.len();
        }
        d.simplified()
    }

    // As splices over the text it applies to, in its order: where each starts, how much it cuts, what
    // it puts in, and the pins that brings back.
    pub(crate) fn splices(&self) -> Vec<(usize, usize, String, Vec<Carried>)> {
        let mut out = Vec::new();
        let mut at = 0;
        let mut open: Option<(usize, usize, String, Vec<Carried>)> = None;
        for op in &self.0 {
            match op {
                Op::Retain(n) => {
                    out.extend(open.take());
                    at += n;
                }
                Op::Insert(text, pins) => {
                    let (_, _, t, carried) = open.get_or_insert_with(|| (at, 0, String::new(), Vec::new()));
                    carried.extend(pins.iter().map(|c| c.at(t.len() + c.at)));
                    t.push_str(text);
                }
                Op::Delete(text) => {
                    let (_, cut, _, _) = open.get_or_insert_with(|| (at, 0, String::new(), Vec::new()));
                    *cut += text.len();
                    at += text.len();
                }
            }
        }
        out.extend(open);
        out
    }

    // Adjacent ops of one kind join, and an insert goes before a delete at the same spot, so two
    // deltas that do the same have the same ops.
    fn push(&mut self, op: Op) {
        match op {
            Op::Retain(0) => {}
            Op::Delete(ref text) if text.is_empty() => {}
            Op::Insert(ref text, ref pins) if text.is_empty() && pins.is_empty() => {}
            Op::Insert(text, pins) => {
                let at = if matches!(self.0.last(), Some(Op::Delete(_))) { self.0.len() - 1 } else { self.0.len() };
                if at > 0
                    && let Op::Insert(before, carried) = &mut self.0[at - 1]
                {
                    carried.extend(pins.into_iter().map(|c| c.at(before.len() + c.at)));
                    before.push_str(&text);
                    return;
                }
                self.0.insert(at, Op::Insert(text, pins));
            }
            Op::Retain(n) => match self.0.last_mut() {
                Some(Op::Retain(m)) => *m += n,
                _ => self.0.push(Op::Retain(n)),
            },
            Op::Delete(text) => match self.0.last_mut() {
                Some(Op::Delete(before)) => before.push_str(&text),
                _ => self.0.push(Op::Delete(text)),
            },
        }
    }

    // Pins put at `at`, a place in the text this delta makes: inside an insert there, or on a point
    // of their own.
    pub(crate) fn mark(&mut self, at: usize, pins: Vec<Carried>) {
        let mut out = Delta::default();
        let mut made = 0;
        let mut pins = Some(pins);
        for op in std::mem::take(&mut self.0) {
            let len = made_by(&op);
            if made <= at
                && at <= made + len
                && !matches!(op, Op::Delete(_))
                && let Some(pins) = pins.take()
            {
                let o = at - made;
                match op {
                    Op::Retain(n) => {
                        out.push(Op::Retain(o));
                        out.push(Op::Insert(String::new(), pins));
                        out.push(Op::Retain(n - o));
                    }
                    Op::Insert(text, mut carried) => {
                        carried.extend(pins.into_iter().map(|c| c.at(o)));
                        out.push(Op::Insert(text, carried));
                    }
                    Op::Delete(_) => unreachable!("a delete makes no text"),
                }
                made += len;
                continue;
            }
            made += len;
            out.push(op);
        }
        if let Some(pins) = pins {
            out.push(Op::Retain(at - made));
            out.push(Op::Insert(String::new(), pins));
        }
        *self = out;
    }

    // What an insert and the delete after it share at both ends is text that stays, so it is kept
    // instead; the pins on it stay at their place in it.
    fn simplified(self) -> Self {
        let mut out = Delta::default();
        let mut ops = self.0.into_iter().peekable();
        while let Some(op) = ops.next() {
            let Op::Insert(text, pins) = op else {
                out.push(op);
                continue;
            };
            let Some(Op::Delete(cut)) = ops.peek() else {
                out.push(Op::Insert(text, pins));
                continue;
            };
            let (pre, post) = affixes(cut, &text);
            let (cut, mid) = (&cut[pre..cut.len() - post], &text[pre..text.len() - post]);
            let side = |c: &Carried, lo: usize, hi: usize| lo <= c.at && c.at <= hi;
            let head: Vec<Carried> = pins.iter().filter(|c| c.at < pre).copied().collect();
            let middle: Vec<Carried> = pins.iter().filter(|c| side(c, pre, pre + mid.len())).map(|c| c.at(c.at - pre)).collect();
            let tail: Vec<Carried> =
                pins.iter().filter(|c| c.at > pre + mid.len()).map(|c| c.at(c.at - pre - mid.len())).collect();
            let kept = |out: &mut Delta, n: usize, mut pins: Vec<Carried>| {
                pins.sort_by_key(|c| c.at);
                let mut at = 0;
                for c in pins {
                    out.push(Op::Retain(c.at - at));
                    out.push(Op::Insert(String::new(), vec![c.at(0)]));
                    at = c.at;
                }
                out.push(Op::Retain(n - at));
            };
            kept(&mut out, pre, head);
            out.push(Op::Insert(mid.to_string(), middle));
            out.push(Op::Delete(cut.to_string()));
            kept(&mut out, post, tail);
            ops.next();
        }
        out
    }

    fn chop(mut self) -> Self {
        if matches!(self.0.last(), Some(Op::Retain(_))) {
            self.0.pop();
        }
        self
    }

    // `self`, then `then`, as one delta over the text `self` applies to. Text `self` inserts and
    // `then` deletes never shows up, and the pins it carried stay at the point where it was.
    //
    // A pin of `self` that ends up on a point where `then` puts text in takes the side its gravity
    // says, as a pin in the buffer would: `here` is where that point started, before `then`'s text.
    pub(crate) fn compose(&self, then: &Delta) -> Delta {
        let (mut a, mut b) = (Ops::new(&self.0), Ops::new(&then.0));
        let mut out = Composed { delta: Delta::default(), made: 0, here: 0 };
        while !a.done() || !b.done() {
            if matches!(b.peek(), Some(Op::Insert(..))) {
                out.push(b.take(usize::MAX));
            } else if matches!(a.peek(), Some(Op::Delete(_))) {
                out.push(a.take(usize::MAX));
            } else if matches!(a.peek(), Some(Op::Insert(t, _)) if t.is_empty()) {
                let Op::Insert(_, pins) = a.take(usize::MAX) else { unreachable!("peeked an insert") };
                out.pins(pins);
            } else {
                let n = a.len().min(b.len());
                match (a.take(n), b.take(n)) {
                    (Op::Retain(_), Op::Retain(_)) => out.push(Op::Retain(n)),
                    (Op::Insert(text, pins), Op::Retain(_)) => {
                        let (at_start, inside): (Vec<_>, Vec<_>) = pins.into_iter().partition(|c| c.at == 0);
                        out.pins(at_start);
                        out.push(Op::Insert(text, inside));
                    }
                    (Op::Retain(_), cut @ Op::Delete(_)) => out.push(cut),
                    (Op::Insert(_, pins), Op::Delete(_)) => out.pins(pins),
                    _ => {}
                }
                out.here = out.made;
            }
        }
        out.delta.simplified().chop()
    }

    // `self` moved past `other`, both over the same text: what still applies once `other` has.
    // `other`'s text stays, inside a range of `self` too, and what `other` already deleted is
    // skipped. At one spot, what `self` inserts goes first.
    pub(crate) fn transform(&self, other: &Delta) -> Delta {
        let (mut a, mut b) = (Ops::new(&self.0), Ops::new(&other.0));
        let mut out = Delta::default();
        while !a.done() || !b.done() {
            if matches!(a.peek(), Some(Op::Insert(..))) {
                out.push(a.take(usize::MAX));
            } else if let Some(Op::Insert(text, _)) = b.peek() {
                out.push(Op::Retain(text.len()));
                b.take(usize::MAX);
            } else {
                let n = a.len().min(b.len());
                match (a.take(n), b.take(n)) {
                    (_, Op::Delete(_)) => {}
                    (cut @ Op::Delete(_), _) => out.push(cut),
                    _ => out.push(Op::Retain(n)),
                }
            }
        }
        out.chop()
    }
}

// How many bytes `a` and `b` share at the start and, apart from those, at the end, on char
// boundaries of both.
fn affixes(a: &str, b: &str) -> (usize, usize) {
    let fits = |n: usize| a.is_char_boundary(n) && b.is_char_boundary(n);
    let mut pre = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !fits(pre) {
        pre -= 1;
    }
    let (a, b) = (&a[pre..], &b[pre..]);
    let fits = |n: usize| a.is_char_boundary(a.len() - n) && b.is_char_boundary(b.len() - n);
    let mut post = a.bytes().rev().zip(b.bytes().rev()).take_while(|(x, y)| x == y).count();
    while !fits(post) {
        post -= 1;
    }
    (pre, post)
}

fn made_by(op: &Op) -> usize {
    match op {
        Op::Retain(n) => *n,
        Op::Insert(text, _) => text.len(),
        Op::Delete(_) => 0,
    }
}

// What `compose` builds, with how much text it makes so far and where the point at hand started.
struct Composed {
    delta: Delta,
    made: usize,
    here: usize,
}

impl Composed {
    fn push(&mut self, op: Op) {
        self.made += made_by(&op);
        self.delta.push(op);
    }

    // Pins on the point at hand: a left one before what was put in there, a right one after.
    fn pins(&mut self, pins: Vec<Carried>) {
        let (left, right): (Vec<_>, Vec<_>) = pins.into_iter().map(|c| c.at(0)).partition(|c| c.left);
        if !left.is_empty() {
            if self.here == self.made {
                self.delta.push(Op::Insert(String::new(), left));
            } else {
                self.delta.mark(self.here, left);
            }
        }
        self.delta.push(Op::Insert(String::new(), right));
    }
}

// Reads ops a piece at a time; past the last one, everything is kept.
struct Ops<'a> {
    ops: &'a [Op],
    at: usize,
    // How much of the op at `at` was already taken.
    used: usize,
}

impl<'a> Ops<'a> {
    fn new(ops: &'a [Op]) -> Self {
        Ops { ops, at: 0, used: 0 }
    }

    fn done(&self) -> bool {
        self.at == self.ops.len()
    }

    fn peek(&self) -> Option<&Op> {
        self.ops.get(self.at)
    }

    fn len(&self) -> usize {
        match self.peek() {
            Some(Op::Retain(n)) => n - self.used,
            Some(Op::Delete(text) | Op::Insert(text, _)) => text.len() - self.used,
            None => usize::MAX,
        }
    }

    // Up to `n` of the op at hand; text splits at a char boundary, since every length here comes
    // from one. A pin between two pieces goes with the second, and one at the very end with the last.
    fn take(&mut self, n: usize) -> Op {
        let Some(op) = self.ops.get(self.at) else { return Op::Retain(n) };
        let n = n.min(self.len());
        let from = self.used;
        self.used += n;
        let piece = match op {
            Op::Retain(_) => Op::Retain(n),
            Op::Delete(text) => Op::Delete(text[from..from + n].to_string()),
            Op::Insert(text, pins) => Op::Insert(
                text[from..from + n].to_string(),
                pins.iter()
                    .filter(|c| from <= c.at && (c.at < from + n || (c.at == from + n && from + n == text.len())))
                    .map(|c| c.at(c.at - from))
                    .collect(),
            ),
        };
        if self.len() == 0 {
            self.at += 1;
            self.used = 0;
        }
        piece
    }
}

#[cfg(test)]
#[path = "tests/delta.rs"]
mod tests;
