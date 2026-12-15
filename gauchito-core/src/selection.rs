use ropey::RopeSlice;

use crate::buffer::Buffer;
use crate::fragments::Anchor;
use crate::grapheme::{ceil_grapheme_boundary, floor_grapheme_boundary};
use crate::splice::Gravity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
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

// A range is two anchors, its anchor and its head: each holds on to a byte of the text, so every
// edit moves it and an undo brings it back, with no code here.
pub struct Selection {
    ranges: Vec<(Anchor, Anchor)>,
    primary: usize,
}

impl Selection {
    pub fn new(buf: &Buffer, pos: usize) -> Self {
        let mut selection = Selection { ranges: Vec::new(), primary: 0 };
        let gravity = (Gravity::Left, Gravity::Left);

        selection.set(buf, &[Span { anchor: pos, head: pos, gravity }], 0);

        selection
    }

    pub fn spans(&self, buf: &Buffer) -> (Vec<Span>, usize) {
        let text = buf.text().slice(..);
        let mut aligned = Vec::new();

        for &(anchor, head) in &self.ranges {
            let gravity = (anchor.gravity(), head.gravity());
            let span = Span { anchor: buf.fragments().place(anchor), head: buf.fragments().place(head), gravity };

            aligned.push(align(&text, span));
        }

        normalize(&aligned, self.primary)
    }

    pub fn set(&mut self, buf: &Buffer, spans: &[Span], primary: usize) {
        assert!(primary < spans.len(), "the primary is one of the ranges");

        let (spans, primary) = normalize(spans, primary);

        self.ranges.clear();

        for span in spans {
            let anchor = buf.fragments().anchor(span.anchor, span.gravity.0);
            let head = buf.fragments().anchor(span.head, span.gravity.1);

            self.ranges.push((anchor, head));
        }

        self.primary = primary;
    }

    pub fn pins(&self, buf: &Buffer) -> Vec<(String, String)> {
        let mut pins = Vec::new();

        for &(anchor, head) in &self.ranges {
            pins.push((buf.anchor_text(anchor), buf.anchor_text(head)));
        }

        pins
    }
}

fn stretch(span: Span) -> Stretch {
    let anchor = (span.anchor, span.gravity.0);
    let head = (span.head, span.gravity.1);

    if span.head < span.anchor {
        return Stretch { from: head, to: anchor, backward: true };
    }

    Stretch { from: anchor, to: head, backward: false }
}

fn span(stretch: Stretch) -> Span {
    let (anchor, head) = if stretch.backward { (stretch.to, stretch.from) } else { (stretch.from, stretch.to) };

    Span { anchor: anchor.0, head: head.0, gravity: (anchor.1, head.1) }
}

fn align(text: &RopeSlice, range: Span) -> Span {
    let mut s = stretch(range);
    let empty = s.from.0 == s.to.0;

    s.from.0 = floor_grapheme_boundary(text, s.from.0);
    s.to.0 = if empty { s.from.0 } else { ceil_grapheme_boundary(text, s.to.0) };

    span(s)
}

// Sorted, with ranges that overlap merged, as Helix does: two that only touch stay apart, so `s\d`
// over `42` keeps two digits, and two that start at the same place are one. A merged range points
// backward only when both did, and the primary ends on the range it was or on the one it merged
// into: https://github.com/helix-editor/helix/blob/master/helix-core/src/selection.rs
fn normalize(spans: &[Span], primary: usize) -> (Vec<Span>, usize) {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    let mut merged: Vec<Stretch> = Vec::new();
    let mut held = 0;

    order.sort_by_key(|&i| {
        let s = stretch(spans[i]);

        (s.from.0, s.to.0)
    });

    for i in order {
        let s = stretch(spans[i]);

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
        out.push(span(s));
    }

    (out, held)
}

#[cfg(test)]
#[path = "tests/selection.rs"]
mod tests;
