use ropey::RopeSlice;

use crate::buffer::Buffer;
use crate::fragments::Pin;
use crate::grapheme::{ceil_grapheme_boundary, floor_grapheme_boundary};
use crate::splice::Gravity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub anchor: usize,
    pub head: usize,
    pub gravity: (Gravity, Gravity),
}

type End = (usize, Gravity);

// A range with its ends in the order of the text, which is what sorting, merging and aligning
// read. `anchor` and `head` are the same two ends as the config names them. Zed keeps a selection
// as start, end and reversed, and CodeMirror as from, to and a flag:
// https://github.com/zed-industries/zed/blob/main/crates/text/src/selection.rs
#[derive(Clone, Copy)]
struct Stretch {
    from: End,
    to: End,
    backward: bool,
}

// A range is two pins, its anchor's and its head's: each holds on to a byte of the text, so every
// edit moves it and an undo brings it back, with no code here.
pub struct Selection {
    ranges: Vec<(Pin, Pin)>,
    primary: usize,
}

impl Selection {
    pub fn new(buf: &Buffer, pos: usize) -> Self {
        let mut selection = Selection { ranges: Vec::new(), primary: 0 };
        let gravity = (Gravity::Left, Gravity::Left);

        selection.set(buf, &[Range { anchor: pos, head: pos, gravity }], 0);

        selection
    }

    pub fn ranges(&self, buf: &Buffer) -> (Vec<Range>, usize) {
        let text = buf.text().slice(..);
        let mut aligned = Vec::new();

        for &(anchor, head) in &self.ranges {
            let gravity = (anchor.gravity(), head.gravity());
            let range = Range { anchor: buf.fragments().place(anchor), head: buf.fragments().place(head), gravity };

            aligned.push(align(&text, range));
        }

        normalize(&aligned, self.primary)
    }

    pub fn set(&mut self, buf: &Buffer, ranges: &[Range], primary: usize) {
        assert!(primary < ranges.len(), "the primary is one of the ranges");

        let (ranges, primary) = normalize(ranges, primary);

        self.ranges.clear();

        for range in ranges {
            let anchor = buf.fragments().pin(range.anchor, range.gravity.0);
            let head = buf.fragments().pin(range.head, range.gravity.1);

            self.ranges.push((anchor, head));
        }

        self.primary = primary;
    }
}

impl From<Range> for Stretch {
    fn from(range: Range) -> Stretch {
        let anchor = (range.anchor, range.gravity.0);
        let head = (range.head, range.gravity.1);

        if range.head < range.anchor {
            return Stretch { from: head, to: anchor, backward: true };
        }

        Stretch { from: anchor, to: head, backward: false }
    }
}

impl From<Stretch> for Range {
    fn from(stretch: Stretch) -> Range {
        let (anchor, head) = if stretch.backward { (stretch.to, stretch.from) } else { (stretch.from, stretch.to) };

        Range { anchor: anchor.0, head: head.0, gravity: (anchor.1, head.1) }
    }
}

fn align(text: &RopeSlice, range: Range) -> Range {
    let mut s = Stretch::from(range);
    let empty = s.from.0 == s.to.0;

    s.from.0 = floor_grapheme_boundary(text, s.from.0);
    s.to.0 = if empty { s.from.0 } else { ceil_grapheme_boundary(text, s.to.0) };

    Range::from(s)
}

// Sorted, with ranges that overlap merged, as Helix does: two that only touch stay apart, so `s\d`
// over `42` keeps two digits, and two that start at the same place are one. A merged range points
// backward only when both did, and the primary ends on the range it was or on the one it merged
// into: https://github.com/helix-editor/helix/blob/master/helix-core/src/selection.rs
fn normalize(ranges: &[Range], primary: usize) -> (Vec<Range>, usize) {
    let mut order: Vec<usize> = (0..ranges.len()).collect();
    let mut merged: Vec<Stretch> = Vec::new();
    let mut held = 0;

    order.sort_by_key(|&i| {
        let s = Stretch::from(ranges[i]);

        (s.from.0, s.to.0)
    });

    for i in order {
        let s = Stretch::from(ranges[i]);

        match merged.last_mut() {
            Some(last) if s.from.0 == last.from.0 || s.from.0 < last.to.0 => {
                if s.to.0 > last.to.0 {
                    last.to = s.to;
                }

                last.backward = last.backward && s.backward;
            }
            _ => merged.push(s),
        }

        if i == primary {
            held = merged.len() - 1;
        }
    }

    let mut out = Vec::new();

    for s in merged {
        out.push(Range::from(s));
    }

    (out, held)
}

#[cfg(test)]
#[path = "tests/selection.rs"]
mod tests;
