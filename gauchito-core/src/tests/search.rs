use std::sync::atomic::AtomicBool;

use ropey::Rope;

use super::{Take, search};

fn find(text: &Rope, pattern: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    search(text, pattern, from, to, Take::All, &AtomicBool::new(false)).unwrap()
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

    assert!(search(&text, "(", 0, 3, Take::All, &AtomicBool::new(false)).is_err());
    assert!(search(&text, "b", 0, 3, Take::All, &AtomicBool::new(true)).unwrap().is_empty());
}

#[test]
fn the_first_or_the_last_matches_come_in_text_order() {
    let text = Rope::from_str("a1 a2 a3 a4");
    let take = |take| search(&text, r"a\d", 0, text.len(), take, &AtomicBool::new(false)).unwrap();

    assert_eq!(take(Take::First(2)), [(0, 2), (3, 5)]);
    assert_eq!(take(Take::Last(2)), [(6, 8), (9, 11)]);
    assert_eq!(take(Take::Last(9)).len(), 4);
    assert!(take(Take::First(0)).is_empty());
    assert!(take(Take::Last(0)).is_empty());
}
