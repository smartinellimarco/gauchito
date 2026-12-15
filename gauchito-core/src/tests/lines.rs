use ropey::Rope;

use crate::lines::{
    CharClass, LINES, char_class, first_non_whitespace, last_line, left_inline, line_end, line_of, line_start,
    right_inline,
};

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
fn a_text_that_ends_with_a_line_break_has_an_empty_last_line() {
    assert_eq!(last_line(&rope("").slice(..)), 0);
    assert_eq!(last_line(&rope("abc").slice(..)), 0);
    assert_eq!(last_line(&rope("abc\n").slice(..)), 1);
    assert_eq!(last_line(&rope("abc\ndef").slice(..)), 1);
    assert_eq!(last_line(&rope("abc\ndef\n").slice(..)), 2);
    assert_eq!(last_line(&rope("abc\n\n").slice(..)), 2);
}

#[test]
fn a_line_starts_after_the_break_before_it() {
    assert_eq!(line_start(&rope("abc\ndef\nghi").slice(..), 1), 4);
    assert_eq!(line_start(&rope("abc\n").slice(..), 1), 4);
}

#[test]
fn a_line_ends_after_its_last_char_and_before_its_break() {
    assert_eq!(line_end(&rope("abc\ndef").slice(..), 0), 3);
    assert_eq!(line_end(&rope("añ\r\ndef").slice(..), 0), 3);
    assert_eq!(line_end(&rope("ab\rcd").slice(..), 0), 2);
    assert_eq!(line_end(&rope("abc").slice(..), 0), 3);
    assert_eq!(line_end(&rope("abc\n\ndef").slice(..), 1), 4);
    assert_eq!(line_end(&rope("abc\n").slice(..), 1), 4);
    assert_eq!(line_end(&rope("").slice(..), 0), 0);
}

#[test]
fn the_lines_agree_with_the_text_split_at_its_breaks() {
    let alphabet = ["a", "é", "\n", "\r"];
    let mut texts = vec![String::new()];

    for _ in 0..6 {
        let mut longer = Vec::new();

        for text in &texts {
            for part in alphabet {
                longer.push(format!("{text}{part}"));
            }
        }

        texts.extend(longer);
        texts.dedup();
    }

    for text in &texts {
        let whole = rope(text);
        let t = whole.slice(..);
        let mut start = 0;

        for line in 0..=last_line(&t) {
            let content = t.line(line, LINES).to_string();
            let bare = content.trim_end_matches(['\n', '\r']);

            assert_eq!(line_start(&t, line), start, "{text:?} line {line}");
            assert_eq!(line_end(&t, line), start + bare.len(), "{text:?} line {line}");
            assert_eq!(line_of(&t, start), line, "{text:?} line {line}");

            start += content.len();
        }

        assert_eq!(start, text.len(), "{text:?}");
    }
}

#[test]
fn a_step_in_a_line_stops_at_its_ends() {
    let text = rope("añ\ndef");
    let t = text.slice(..);

    assert_eq!(left_inline(&t, 3), 1);
    assert_eq!(left_inline(&t, 0), 0);
    assert_eq!(left_inline(&t, 4), 4);
    assert_eq!(right_inline(&t, 1), 3);
    assert_eq!(right_inline(&t, 3), 3);
    assert_eq!(right_inline(&t, 7), 7);
}

#[test]
fn the_first_char_of_a_line_that_is_not_blank() {
    assert_eq!(first_non_whitespace(&rope("  \thello").slice(..), 0), 3);
    assert_eq!(first_non_whitespace(&rope("hello").slice(..), 0), 0);
    assert_eq!(first_non_whitespace(&rope("a\n  b").slice(..), 4), 4);
    assert_eq!(first_non_whitespace(&rope("  \n").slice(..), 0), 2);
}
