use std::sync::atomic::{AtomicBool, Ordering};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use unicode_segmentation::UnicodeSegmentation;

pub struct Hit {
    pub index: usize,
    // Where each matched grapheme starts, in bytes of the item.
    pub positions: Vec<usize>,
}

// The best `n` items for `query`, the way Helix's picker ranks them: fzf's syntax (`'exact`,
// `^prefix`, `suffix$`, `!not`), smart case, and with `paths` a bonus after each `/`. Ties keep the
// order of the items. Also answers how many items match at all. Stops early, with what it has,
// once `cancelled` is set.
pub fn best(
    items: &[String],
    paths: bool,
    query: &str,
    n: usize,
    cancelled: &AtomicBool,
) -> (Vec<Hit>, usize) {
    let config = if paths {
        Config::DEFAULT.match_paths()
    } else {
        Config::DEFAULT
    };
    let mut matcher = Matcher::new(config);
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        if let Some(score) = pattern.score(Utf32Str::new(item, &mut buf), &mut matcher) {
            scored.push((score, index));
        }
    }
    let total = scored.len();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.truncate(n);
    let hits = scored
        .into_iter()
        .map(|(_, index)| {
            let item = &items[index];
            let haystack = Utf32Str::new(item, &mut buf);
            // Ascii counts bytes; otherwise nucleo counts graphemes.
            let ascii = matches!(haystack, Utf32Str::Ascii(_));
            let mut indices = Vec::new();
            pattern.indices(haystack, &mut matcher, &mut indices);
            indices.sort_unstable();
            indices.dedup();
            let starts: Vec<usize> = if ascii {
                Vec::new()
            } else {
                item.grapheme_indices(true).map(|(at, _)| at).collect()
            };
            let positions = indices
                .into_iter()
                .map(|i| if ascii { i as usize } else { starts[i as usize] })
                .collect();
            Hit { index, positions }
        })
        .collect();
    (hits, total)
}

#[cfg(test)]
#[path = "tests/fuzzy.rs"]
mod tests;
