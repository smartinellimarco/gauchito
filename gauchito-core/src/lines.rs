use ropey::{LineType, RopeSlice};

use crate::grapheme::{next_grapheme_boundary, prev_grapheme_boundary};

pub const LINES: LineType = LineType::LF_CR;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CharClass {
    Eol,
    Whitespace,
    Word,
    Punct,
}

pub fn char_class(c: char, word: &str) -> CharClass {
    if c == '\n' || c == '\r' {
        CharClass::Eol
    } else if c.is_whitespace() {
        CharClass::Whitespace
    } else if c.is_alphanumeric() || word.contains(c) {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

// A text measured in lines: how many it has, where each starts, where its content ends before the
// line break, and which one a position is on. A text that ends with a line break has an empty last
// line, which a cursor can stand on. The rope keeps the count of line breaks in its nodes, so each
// of these is a walk down it: https://docs.rs/ropey/2.0.0-beta.1/ropey/struct.RopeSlice.html
pub fn last_line(text: &RopeSlice) -> usize {
    text.len_lines(LINES) - 1
}

pub fn line_of(text: &RopeSlice, pos: usize) -> usize {
    text.byte_to_line_idx(pos, LINES)
}

pub fn line_start(text: &RopeSlice, line: usize) -> usize {
    text.line_to_byte_idx(line, LINES)
}

pub fn line_end(text: &RopeSlice, line: usize) -> usize {
    let content = text.line(line, LINES);

    line_start(text, line) + content.trailing_line_break_idx(LINES).unwrap_or(content.len())
}

pub fn left_inline(text: &RopeSlice, pos: usize) -> usize {
    if pos <= line_start(text, line_of(text, pos)) { pos } else { prev_grapheme_boundary(text, pos) }
}

pub fn right_inline(text: &RopeSlice, pos: usize) -> usize {
    if pos >= line_end(text, line_of(text, pos)) { pos } else { next_grapheme_boundary(text, pos) }
}

pub fn first_non_whitespace(text: &RopeSlice, pos: usize) -> usize {
    let line = line_of(text, pos);
    let mut at = line_start(text, line);

    for c in text.line(line, LINES).chars() {
        if char_class(c, "") != CharClass::Whitespace {
            break;
        }

        at += c.len_utf8();
    }

    at
}

#[cfg(test)]
#[path = "tests/lines.rs"]
mod tests;
