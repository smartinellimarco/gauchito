use similar::{DiffTag, TextDiff};

use crate::splice::Splice;

// Past this, a replaced block changes as a whole: a char diff of it costs more than it saves.
const CHAR_DIFF_LIMIT: usize = 10_000;

pub fn splices(old: &str, new: &str) -> Vec<Splice> {
    let mut splices = Vec::new();
    let lines = TextDiff::from_lines(old, new);
    let old_starts = starts(lines.iter_old_slices());
    let new_starts = starts(lines.iter_new_slices());

    for op in lines.ops() {
        let (tag, o, n) = op.as_tag_tuple();

        if tag == DiffTag::Equal {
            continue;
        }

        let (p, q) = (old_starts[o.start], old_starts[o.end]);
        let (a, b) = (new_starts[n.start], new_starts[n.end]);

        if tag == DiffTag::Replace && (q - p) + (b - a) <= CHAR_DIFF_LIMIT {
            chars(&old[p..q], &new[a..b], p, &mut splices);
        } else {
            splices.push(Splice::new(p, q, new[a..b].to_string()));
        }
    }

    splices
}

fn chars(old: &str, new: &str, base: usize, splices: &mut Vec<Splice>) {
    let chars = TextDiff::from_chars(old, new);
    let old_starts = starts(chars.iter_old_slices());
    let new_starts = starts(chars.iter_new_slices());

    for op in chars.ops() {
        let (tag, o, n) = op.as_tag_tuple();

        if tag == DiffTag::Equal {
            continue;
        }

        let (p, q) = (old_starts[o.start], old_starts[o.end]);
        let (a, b) = (new_starts[n.start], new_starts[n.end]);

        // Shift the offsets from the block to the whole text.
        splices.push(Splice::new(base + p, base + q, new[a..b].to_string()));
    }
}

// Byte offset where each token starts, plus the end of the last one.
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
