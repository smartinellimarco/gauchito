use ropey::Rope;

use super::*;

fn columns(text: &str) -> Vec<(usize, usize, usize)> {
    let rope = Rope::from_str(text);
    let Line { glyphs, .. } = layout(&rope.slice(..), 0, 8, true);
    glyphs.iter().map(|glyph| (glyph.byte, glyph.column, glyph.width)).collect()
}

#[test]
fn a_tab_goes_to_the_next_stop() {
    assert_eq!(columns("a\tb"), [(0, 0, 1), (1, 1, 7), (2, 8, 1)]);
}

#[test]
fn wide_chars_take_two_columns_and_accents_stay_with_their_letter() {
    assert_eq!(columns("漢e\u{301}x"), [(0, 0, 2), (3, 2, 1), (6, 3, 1)]);
}

#[test]
fn control_chars_are_spelled_out() {
    let rope = Rope::from_str("\u{1}\u{7f}");
    let Line { glyphs, .. } = layout(&rope.slice(..), 0, 8, true);
    assert_eq!(glyphs[0].shown, "^A");
    assert_eq!(glyphs[1].shown, "^?");
}

#[test]
fn invisible_chars_are_spelled_out_and_keep_the_columns_honest() {
    let rope = Rope::from_str("a\u{200b}b");
    let Line { glyphs, end_column, .. } = layout(&rope.slice(..), 0, 8, true);
    assert_eq!(glyphs[1].shown, "<200b>");
    assert_eq!(glyphs[1].width, 6);
    assert!(glyphs[1].spelled_out);
    assert_eq!(end_column, 8);
}

#[test]
fn a_grapheme_of_many_chars_is_one_symbol() {
    let rope = Rope::from_str("🇦🇷");
    let Line { glyphs, .. } = layout(&rope.slice(..), 0, 8, true);
    assert_eq!(glyphs.len(), 1);
    assert_eq!(glyphs[0].width, 2);
    assert!(!glyphs[0].spelled_out);
}

#[test]
fn the_line_ending_takes_no_columns() {
    let rope = Rope::from_str("ab\r\ncd");
    let Line { glyphs, end_column, end_byte, .. } = layout(&rope.slice(..), 0, 8, true);
    assert_eq!(glyphs.len(), 2);
    assert_eq!((end_column, end_byte), (2, 2));
}

#[test]
fn a_line_holds_its_break_and_the_last_one_the_end_of_the_text() {
    let rope = Rope::from_str("ab\r\ncd");
    let first = layout(&rope.slice(..), 0, 8, true);
    let last = layout(&rope.slice(..), 1, 8, true);
    assert!(first.holds(3) && !first.holds(4));
    assert_eq!(first.column_of(3), 2);
    assert!(last.holds(4) && last.holds(6));
}

#[test]
fn a_line_past_the_last_one_means_the_last() {
    let rope = Rope::from_str("ab\ncd");
    assert_eq!(byte_at(&rope.slice(..), 5, 1, 8, true), 4);
}

#[test]
fn columns_and_bytes_go_both_ways_through_a_tab() {
    let rope = Rope::from_str("a\tb\n");
    let text = rope.slice(..);
    assert_eq!(column_of(&text, 2, 8, true), 8);
    assert_eq!(byte_at(&text, 0, 4, 8, true), 1);
    assert_eq!(byte_at(&text, 0, 8, 8, true), 2);
}

#[test]
fn past_the_line_is_its_end() {
    let rope = Rope::from_str("ab\ncd");
    let text = rope.slice(..);
    assert_eq!(column_of(&text, 2, 8, true), 2);
    assert_eq!(byte_at(&text, 0, 40, 8, true), 2);
}

#[test]
fn without_clustering_a_grapheme_is_its_code_points() {
    use super::{grapheme_width, pieces};
    let piece = |s: &str, w: usize| (s.to_string(), w);
    assert_eq!((grapheme_width("👍🏽", true), grapheme_width("👍🏽", false)), (2, 4));
    assert_eq!(pieces("👍🏽", true), [piece("👍🏽", 2)]);
    assert_eq!(pieces("👍🏽", false), [piece("👍", 2), piece("🏽", 2)]);
    assert_eq!(pieces("e\u{301}", false), [piece("e\u{301}", 1)]);
    assert_eq!(pieces("❤\u{fe0f}", false), [piece("❤", 1)]);
    assert_eq!(pieces("👨\u{200d}👩", false), [piece("👨\u{200d}", 2), piece("👩", 2)]);
}
