use std::ops::Range;

use similar::{DiffTag, TextDiff};

use crate::splice::Splice;

// A stretch of changed lines is diffed again by chars when both sides together are this small. It
// is a size and not the deadline the library offers, so that a reload answers the same splices on
// a slow machine as on a fast one.
const CHAR_DIFF_LIMIT: usize = 10_000;

struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
    replaced: bool,
}

// The splices that turn one text into the other: its lines are diffed, and where a stretch of
// lines was replaced by another, the two are diffed again by chars, as a word diff refines a line
// diff. The diff is Myers' ("An O(ND) Difference Algorithm and Its Variations", 1986:
// http://www.xmailserver.org/diff2.pdf).
pub fn splices(old: &str, new: &str) -> Vec<Splice> {
    let mut splices = Vec::new();

    for lines in hunks(&TextDiff::from_lines(old, new)) {
        let was = &old[lines.old.clone()];
        let now = &new[lines.new.clone()];

        if !lines.replaced || was.len() + now.len() > CHAR_DIFF_LIMIT {
            splices.push(Splice::new(lines.old.start, lines.old.end, now.to_string()));

            continue;
        }

        for chars in hunks(&TextDiff::from_chars(was, now)) {
            let from = lines.old.start + chars.old.start;
            let to = lines.old.start + chars.old.end;

            splices.push(Splice::new(from, to, now[chars.new].to_string()));
        }
    }

    splices
}

fn hunks(diff: &TextDiff<str>) -> Vec<Hunk> {
    let old_starts = starts(diff.iter_old_slices());
    let new_starts = starts(diff.iter_new_slices());
    let mut hunks = Vec::new();

    for op in diff.ops() {
        let (tag, o, n) = op.as_tag_tuple();

        if tag == DiffTag::Equal {
            continue;
        }

        let old = old_starts[o.start]..old_starts[o.end];
        let new = new_starts[n.start]..new_starts[n.end];

        hunks.push(Hunk { old, new, replaced: tag == DiffTag::Replace });
    }

    hunks
}

fn starts<'a>(tokens: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let mut starts = vec![0];

    for token in tokens {
        starts.push(starts[starts.len() - 1] + token.len());
    }

    starts
}

#[cfg(test)]
#[path = "tests/diff.rs"]
mod tests;
