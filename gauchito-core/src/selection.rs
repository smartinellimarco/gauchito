use ropey::RopeSlice;

use crate::buffer::Buffer;
use crate::grapheme::{ceil_grapheme_boundary, floor_grapheme_boundary};
use crate::marks::{MarkId, Namespace, Spec};
use crate::splice::{Author, Gravity};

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

fn align(text: &RopeSlice, span: Span) -> Span {
    let lo = floor_grapheme_boundary(text, span.lo());
    let hi = if span.anchor == span.head {
        lo
    } else {
        ceil_grapheme_boundary(text, span.hi())
    };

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
