use crate::movement::{
    CharClass, char_class, last_navigable_line, move_first_non_whitespace, move_grapheme,
    move_line_end, move_line_start, move_to_line,
};
use ropey::Rope;

fn rope(s: &str) -> Rope {
    Rope::from_str(s)
}

#[test]
fn classify_chars() {
    assert_eq!(char_class('\n', ""), CharClass::Eol);
    assert_eq!(char_class('\r', ""), CharClass::Eol);
    assert_eq!(char_class(' ', ""), CharClass::Whitespace);
    assert_eq!(char_class('\t', ""), CharClass::Whitespace);
    assert_eq!(char_class('a', ""), CharClass::Word);
    assert_eq!(char_class('ñ', ""), CharClass::Word);
    assert_eq!(char_class('9', ""), CharClass::Word);
    assert_eq!(char_class('_', ""), CharClass::Punct);
    assert_eq!(char_class('_', "_-"), CharClass::Word);
    assert_eq!(char_class('-', "_-"), CharClass::Word);
    assert_eq!(char_class('(', "_-"), CharClass::Punct);
}

#[test]
fn h_move_clamps_at_start() {
    let text = rope("hello");

    assert_eq!(move_grapheme(&text.slice(..), 0, -1), 0);
}

#[test]
fn l_move_clamps_at_end() {
    let text = rope("hi");

    assert_eq!(move_grapheme(&text.slice(..), 2, 5), 2);
}

#[test]
fn last_navigable_line_handles_empty_and_trailing_newline() {
    assert_eq!(last_navigable_line(&rope("").slice(..)), 0);
    assert_eq!(last_navigable_line(&rope("abc").slice(..)), 0);
    assert_eq!(last_navigable_line(&rope("abc\n").slice(..)), 1);
    assert_eq!(last_navigable_line(&rope("abc\ndef").slice(..)), 1);
    assert_eq!(last_navigable_line(&rope("abc\ndef\n").slice(..)), 2);
    assert_eq!(last_navigable_line(&rope("abc\n\n").slice(..)), 2);
}

#[test]
fn move_to_line_basic() {
    assert_eq!(move_to_line(&rope("abc\ndef\nghi").slice(..), 1), 4);
}

#[test]
fn move_to_line_clamps() {
    assert_eq!(move_to_line(&rope("abc\ndef").slice(..), 100), 4);
}

#[test]
fn zero_goes_to_line_start() {
    assert_eq!(move_line_start(&rope("abc\ndef").slice(..), 5), 4);
}

#[test]
fn line_end_is_after_the_last_char_and_before_the_break() {
    assert_eq!(move_line_end(&rope("abc\ndef").slice(..), 1), 3);
    assert_eq!(move_line_end(&rope("añ\r\ndef").slice(..), 0), 3);
}

#[test]
fn line_end_on_last_line_no_newline() {
    assert_eq!(move_line_end(&rope("abc").slice(..), 0), 3);
}

#[test]
fn line_end_empty_line() {
    assert_eq!(move_line_end(&rope("abc\n\ndef").slice(..), 4), 4);
}

#[test]
fn first_non_ws_skips_indent() {
    assert_eq!(
        move_first_non_whitespace(&rope("  \thello").slice(..), 0),
        3
    );
}

#[test]
fn first_non_ws_no_indent() {
    assert_eq!(move_first_non_whitespace(&rope("hello").slice(..), 0), 0);
}

#[test]
fn grapheme_moves_step_over_multibyte_clusters() {
    let text = rope("añ👍🏽b");
    let t = text.slice(..);

    assert_eq!(move_grapheme(&t, 1, 1), 3);
    assert_eq!(move_grapheme(&t, 3, 1), 11);
    assert_eq!(move_grapheme(&t, 11, -1), 3);
    assert_eq!(move_grapheme(&t, 11, -2), 1);
}

#[test]
fn grapheme_moves_on_empty_rope_stay_at_zero() {
    let text = rope("");

    assert_eq!(move_grapheme(&text.slice(..), 0, 1), 0);
    assert_eq!(move_grapheme(&text.slice(..), 0, -1), 0);
}

