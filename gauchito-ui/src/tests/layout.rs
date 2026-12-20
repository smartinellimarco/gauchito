use ropey::Rope;

use super::*;

fn line_of(text: &str, n: usize) -> Line {
    layout(&Rope::from_str(text).slice(..), n, 8, true)
}

fn shown(glyph: &Glyph) -> String {
    glyph.atoms.iter().map(|atom| atom.symbol.as_str()).collect()
}

fn atom(symbol: &str, width: usize) -> Atom {
    Atom { symbol: symbol.to_string(), width }
}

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
fn control_chars_are_spelled_out_one_cell_at_a_time() {
    let line = line_of("\u{1}\u{7f}\u{9b}", 0);

    assert_eq!(line.glyphs[0].atoms, [atom("^", 1), atom("A", 1)]);
    assert_eq!(shown(&line.glyphs[1]), "^?");
    assert_eq!(shown(&line.glyphs[2]), "<009b>");
}

#[test]
fn invisible_chars_are_spelled_out_and_keep_the_columns_honest() {
    let line = line_of("a\u{200b}b", 0);

    assert_eq!(shown(&line.glyphs[1]), "<200b>");
    assert_eq!(line.glyphs[1].width, 6);
    assert_eq!(line.end_column, 8);
}

#[test]
fn a_grapheme_of_many_chars_is_one_atom() {
    let line = line_of("🇦🇷", 0);

    assert_eq!(line.glyphs.len(), 1);
    assert_eq!(line.glyphs[0].atoms, [atom("🇦🇷", 2)]);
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
fn columns_and_bytes_go_both_ways_through_a_tab() {
    let line = line_of("a\tb\n", 0);

    assert_eq!(line.column_of(2), 8);
    assert_eq!((line.byte_at(4), line.byte_at(8)), (1, 2));
}

#[test]
fn past_the_line_is_its_end() {
    let line = line_of("ab\ncd", 0);

    assert_eq!((line.column_of(2), line.byte_at(40)), (2, 2));
}

#[test]
fn without_clustering_a_grapheme_is_its_code_points() {
    assert_eq!(atoms("👍🏽", true), [atom("👍🏽", 2)]);
    assert_eq!(atoms("👍🏽", false), [atom("👍", 2), atom("🏽", 2)]);
    assert_eq!(atoms("e\u{301}", false), [atom("e\u{301}", 1)]);
    assert_eq!(atoms("❤\u{fe0f}", false), [atom("❤", 1)]);
    assert_eq!(atoms("👨\u{200d}👩", false), [atom("👨\u{200d}", 2), atom("👩", 2)]);
}

#[test]
fn a_string_leaves_out_what_takes_no_room_and_control_chars() {
    assert_eq!(atoms("a\t\u{200b}b", true), [atom("a", 1), atom("b", 1)]);
    assert_eq!(width("a\t\u{200b}日", true), 3);
}
