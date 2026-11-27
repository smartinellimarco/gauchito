use std::sync::atomic::AtomicBool;

use ropey::Rope;

use super::search;

fn find(text: &Rope, pattern: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    search(text, pattern, from, to, &AtomicBool::new(false)).unwrap()
}

#[test]
fn matches_cross_the_seams_between_chunks() {
    let text = Rope::from_str(&"año mundo ".repeat(10_000));

    assert!(text.chunk_cursor().next(), "the text should span chunks");

    let words = find(&text, r"\bmundo año\b", 0, text.len());

    assert_eq!(words.len(), 9_999);
    assert_eq!(words[0], (5, 15));
}

#[test]
fn only_the_range_is_searched() {
    let text = Rope::from_str("uno dos uno dos");

    assert_eq!(find(&text, "uno", 1, 15), [(8, 11)]);
    assert_eq!(find(&text, r"\w+", 4, 7), [(4, 7)]);
}

#[test]
fn a_bad_pattern_or_a_cancel_stop_it() {
    let text = Rope::from_str("abc");

    assert!(search(&text, "(", 0, 3, &AtomicBool::new(false)).is_err());
    assert!(search(&text, "b", 0, 3, &AtomicBool::new(true)).unwrap().is_empty());
}
