use ropey::{LineType, RopeSlice};

use crate::grapheme::{next_grapheme_boundary, prev_grapheme_boundary};

// A line ends at \n or \r. The two bytes of \r\n are one grapheme, so a cursor never lands between
// them.
pub const LINES: LineType = LineType::LF_CR;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CharClass {
    Eol,
    Whitespace,
    Word,
    Punct,
}

// The line break gets a class of its own, so a walk over spaces stops at the end of the line. A word
// is letters and digits, and the chars in `word`, like zsh's WORDCHARS.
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

// Step `count` graphemes, forward or back, stopping at the ends of the text.
pub fn move_grapheme(text: &RopeSlice, pos: usize, count: isize) -> usize {
    let mut p = pos;

    if count >= 0 {
        for _ in 0..count {
            p = next_grapheme_boundary(text, p);
        }
    } else {
        for _ in 0..count.unsigned_abs() {
            p = prev_grapheme_boundary(text, p);
        }
    }

    p
}

// Counts the empty line after a final line break, which a cursor can stand on.
pub fn last_navigable_line(text: &RopeSlice) -> usize {
    text.len_lines(LINES) - 1
}

pub fn line_of(text: &RopeSlice, pos: usize) -> usize {
    text.byte_to_line_idx(pos, LINES)
}

pub fn line_start(text: &RopeSlice, line: usize) -> usize {
    text.line_to_byte_idx(line, LINES)
}

fn visible_chars(text: &RopeSlice, line: usize) -> impl Iterator<Item = char> {
    text.line(line, LINES)
        .chars()
        .take_while(|&c| char_class(c, "") != CharClass::Eol)
}

// After the last char and before the line break. Vim's normal mode stops one grapheme earlier;
// a config gets that by stepping left.
fn line_end(text: &RopeSlice, line: usize) -> usize {
    line_start(text, line) + visible_chars(text, line).map(char::len_utf8).sum::<usize>()
}

pub fn move_left(text: &RopeSlice, head: usize) -> usize {
    move_grapheme(text, head, -1)
}

pub fn move_right(text: &RopeSlice, head: usize) -> usize {
    move_grapheme(text, head, 1)
}

// The same, stopping at the edges of the line.
pub fn move_left_inline(text: &RopeSlice, head: usize) -> usize {
    if head <= line_start(text, line_of(text, head)) {
        head
    } else {
        move_grapheme(text, head, -1)
    }
}

pub fn move_right_inline(text: &RopeSlice, head: usize) -> usize {
    if head >= line_end(text, line_of(text, head)) {
        head
    } else {
        move_grapheme(text, head, 1)
    }
}

pub fn move_line_start(text: &RopeSlice, head: usize) -> usize {
    line_start(text, line_of(text, head))
}

pub fn move_line_end(text: &RopeSlice, head: usize) -> usize {
    line_end(text, line_of(text, head))
}

// The first char of the line that isn't a blank, or the line's end.
pub fn move_first_non_whitespace(text: &RopeSlice, head: usize) -> usize {
    let line = line_of(text, head);

    line_start(text, line)
        + text
            .line(line, LINES)
            .chars()
            .take_while(|&c| char_class(c, "") == CharClass::Whitespace)
            .map(char::len_utf8)
            .sum::<usize>()
}

pub fn move_doc_end(text: &RopeSlice, _head: usize) -> usize {
    text.len()
}

pub fn move_to_line(text: &RopeSlice, line: usize) -> usize {
    line_start(text, line.min(last_navigable_line(text)))
}

#[cfg(test)]
#[path = "tests/movement.rs"]
mod tests;
