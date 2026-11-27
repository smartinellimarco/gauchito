use ropey::RopeSlice;

use crate::buffer::Buffer;
use crate::grapheme::{ceil_grapheme_boundary, floor_grapheme_boundary};
use crate::marks::{MarkId, Namespace, Spec};
use crate::splice::{Author, Gravity};

// A range as it was at one moment: plain numbers, stale after the next edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub anchor: usize,
    pub head: usize,
}

impl Span {
    fn lo(self) -> usize {
        self.anchor.min(self.head)
    }

    fn hi(self) -> usize {
        self.anchor.max(self.head)
    }
}

// The live ranges of one author over one buffer: marks of its own namespace, so they go with it,
// each with whether its head is before its anchor.
pub struct Selection {
    ns: Namespace,
    author: Author,
    ranges: Vec<(MarkId, bool)>,
    primary: usize,
}

impl Selection {
    pub fn new(buf: &mut Buffer, pos: usize) -> Self {
        let mut selection = Selection { ns: Namespace::new(), author: Author::next(), ranges: Vec::new(), primary: 0 };
        selection.set(buf, &[Span { anchor: pos, head: pos }], 0);
        selection
    }

    pub fn author(&self) -> Author {
        self.author
    }

    // What a reader sees: whole graphemes, sorted, merged, and which range is the primary. The marks
    // stay where the edits left them, so text that comes back finds them where they were.
    pub fn spans(&self, buf: &Buffer) -> (Vec<Span>, usize) {
        let text = buf.text().slice(..);
        let aligned: Vec<Span> = self
            .ranges
            .iter()
            .map(|&(id, backward)| {
                let (lo, hi) = buf.marks.ends(id);
                let span = if backward { Span { anchor: hi, head: lo } } else { Span { anchor: lo, head: hi } };
                align(&text, span)
            })
            .collect();
        normalize(aligned, self.primary)
    }

    pub fn set(&mut self, buf: &mut Buffer, spans: &[Span], primary: usize) {
        assert!(!spans.is_empty(), "a selection has at least one range");
        let (spans, primary) = normalize(spans.to_vec(), primary.min(spans.len() - 1));
        let gravity = Gravity::Author(self.author);
        let specs = spans.iter().map(|s| Spec { from: s.lo(), to: s.hi(), gravity: (gravity, gravity), data: None }).collect();
        buf.marks.clear(&self.ns);
        let ids = buf.marks.mark(&self.ns, specs);
        self.ranges = ids.into_iter().zip(spans.iter().map(|s| s.head < s.anchor)).collect();
        self.primary = primary;
    }
}

// A cursor goes to the start of the grapheme it is in, where it is drawn. A range grows to cover
// every grapheme it touches.
fn align(text: &RopeSlice, span: Span) -> Span {
    // Move the low end back to the start of its grapheme.
    let lo = floor_grapheme_boundary(text, span.lo());
    // A cursor is one point; a range moves its high end forward to the end of its grapheme.
    let hi = if span.anchor == span.head {
        lo
    } else {
        ceil_grapheme_boundary(text, span.hi())
    };
    // Keep the direction the range had.
    if span.anchor <= span.head {
        Span {
            anchor: lo,
            head: hi,
        }
    } else {
        Span {
            anchor: hi,
            head: lo,
        }
    }
}

// Sorted, with ranges that overlap merged, as Helix does: two that only touch stay apart, so `s\d`
// over `42` keeps two digits, and two that start at the same place are one. The primary ends on the
// range it was, or on the one it merged into.
fn normalize(spans: Vec<Span>, primary: usize) -> (Vec<Span>, usize) {
    let held = spans[primary];
    let mut sorted = spans;
    sorted.sort_by_key(|s| (s.lo(), s.hi()));

    let mut out: Vec<Span> = Vec::with_capacity(sorted.len());
    for s in sorted {
        if let Some(last) = out.last_mut()
            && (s.lo() == last.lo() || s.lo() < last.hi())
        {
            let lo = last.lo().min(s.lo());
            let hi = last.hi().max(s.hi());
            *last = if last.anchor <= last.head {
                Span {
                    anchor: lo,
                    head: hi,
                }
            } else {
                Span {
                    anchor: hi,
                    head: lo,
                }
            };
            continue;
        }
        out.push(s);
    }
    let primary = out
        .iter()
        .position(|s| *s == held)
        .or_else(|| {
            out.iter()
                .position(|s| s.lo() <= held.lo() && held.hi() <= s.hi())
        })
        .unwrap_or(0);
    (out, primary)
}

#[cfg(test)]
#[path = "tests/selection.rs"]
mod tests;
