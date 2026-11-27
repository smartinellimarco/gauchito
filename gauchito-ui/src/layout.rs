use ropey::RopeSlice;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use gauchito_core::movement::{LINES, last_navigable_line, line_of, line_start};

// Columns are a fact about the screen, so this lives next to the frame and outside the text core.
// The same line has different columns with a different tab width.

// What one grapheme of a line takes on screen. A tab, a control char or an invisible char is
// spelled out: `shown` is plain text, one cell per char. Any other grapheme is one symbol, however
// many chars it holds.
#[derive(Debug, PartialEq, Eq)]
pub struct Glyph {
    pub byte: usize,
    pub column: usize,
    pub width: usize,
    pub shown: String,
    pub spelled_out: bool,
}

// How many cells a grapheme takes. A terminal that clusters graphemes gives it the width Unicode
// does; one that doesn't lays out each code point on its own, as wcwidth does, so 👍🏽 takes 4.
pub fn grapheme_width(grapheme: &str, clusters: bool) -> usize {
    if clusters { grapheme.width() } else { grapheme.chars().map(|c| c.width().unwrap_or(0)).sum() }
}

// The cells a grapheme is drawn into, each a symbol and its width: the whole grapheme when the
// terminal clusters, else one per code point with width, carrying the zero-width ones after it. A
// piece the cell grid would measure otherwise keeps only its first code point, so ❤️ without
// clustering draws as ❤ in one cell and the rest of the line stays where the terminal puts it.
pub fn pieces(grapheme: &str, clusters: bool) -> Vec<(String, usize)> {
    if clusters {
        return vec![(grapheme.to_string(), grapheme.width())];
    }
    let mut out: Vec<(String, usize)> = Vec::new();
    for c in grapheme.chars() {
        match (c.width().unwrap_or(0), out.last_mut()) {
            (0, Some((symbol, _))) => symbol.push(c),
            (width, _) => out.push((c.to_string(), width)),
        }
    }
    for (symbol, width) in &mut out {
        if symbol.width() != *width {
            symbol.truncate(symbol.chars().next().map_or(0, char::len_utf8));
        }
    }
    out
}

// A line's glyphs from column 0. Its text runs from `start_byte` to `end_byte`, before the break,
// and its positions on to `last_byte`, inside the break or at the end of the text.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    pub start_byte: usize,
    pub end_byte: usize,
    pub last_byte: usize,
    pub end_column: usize,
}

impl Line {
    pub fn holds(&self, byte: usize) -> bool {
        (self.start_byte..=self.last_byte).contains(&byte)
    }

    // A byte inside a grapheme lands on the column where it starts, and the break takes no columns.
    pub fn column_of(&self, byte: usize) -> usize {
        if byte >= self.end_byte {
            return self.end_column;
        }

        let holder = self.glyphs.iter().rfind(|glyph| glyph.byte <= byte);
        holder.map_or(self.end_column, |glyph| glyph.column)
    }
}

pub fn layout(text: &RopeSlice, line: usize, tab_width: usize, clusters: bool) -> Line {
    let start = line_start(text, line);
    // Take the line without its break: the break takes no columns.
    let content = text.line(line, LINES).to_string();
    let content = content.trim_end_matches(['\n', '\r']);

    let mut glyphs = Vec::new();
    let mut column = 0;
    // Walk the line one grapheme at a time, so a flag or a family stays one glyph.
    for (offset, grapheme) in content.grapheme_indices(true) {
        // Spell out what the terminal can't show as is, else draw the grapheme itself.
        let spelled = spelled(grapheme, column, tab_width, clusters);
        let spelled_out = spelled.is_some();
        let width = match &spelled {
            Some(shown) => shown.width(),
            None => grapheme_width(grapheme, clusters),
        };
        let shown = spelled.unwrap_or_else(|| grapheme.to_string());
        glyphs.push(Glyph { byte: start + offset, column, width, shown, spelled_out });
        column += width;
    }
    let end = start + content.len();

    Line { glyphs, start_byte: start, end_byte: end, last_byte: last_position(text, line), end_column: column }
}

// A line's positions run up to where the next one starts; the last line's, to the end of the text.
fn last_position(text: &RopeSlice, line: usize) -> usize {
    if line == last_navigable_line(text) {
        return text.len();
    }

    line_start(text, line + 1) - 1
}

// A terminal gives an invisible char no cell, so it would pull the rest of the line one cell left.
fn spelled(grapheme: &str, column: usize, tab_width: usize, clusters: bool) -> Option<String> {
    match grapheme.as_bytes() {
        // A tab is as many spaces as it takes to reach the next tab stop.
        [b'\t'] => Some(" ".repeat(tab_width - column % tab_width)),
        // A control char is ^ and its letter; delete is ^?.
        [b @ 0..=0x1f] => Some(format!("^{}", (b + 0x40) as char)),
        [0x7f] => Some("^?".to_string()),
        // An invisible char is shown as its number, so it takes cells and the columns stay honest.
        _ if grapheme_width(grapheme, clusters) == 0 => Some(code_points(grapheme)),
        _ => None,
    }
}

fn code_points(grapheme: &str) -> String {
    grapheme.chars().map(|c| format!("<{:04x}>", c as u32)).collect()
}

// The cells `f:text` takes for `text`, measured the way it draws: by grapheme, without control chars.
pub fn width(text: &str, clusters: bool) -> usize {
    text.graphemes(true).filter(|g| !g.contains(char::is_control)).map(|g| grapheme_width(g, clusters)).sum()
}

pub fn column_of(text: &RopeSlice, byte: usize, tab_width: usize, clusters: bool) -> usize {
    layout(text, line_of(text, byte), tab_width, clusters).column_of(byte)
}

// The byte of the grapheme on `column`, or where the line ends past it. Past the last line, the last.
pub fn byte_at(text: &RopeSlice, line: usize, column: usize, tab_width: usize, clusters: bool) -> usize {
    let line = layout(text, line.min(last_navigable_line(text)), tab_width, clusters);
    // A column inside a wide char or a tab gives the byte of the glyph that covers it.
    let glyph = line.glyphs.iter().find(|glyph| column < glyph.column + glyph.width);

    glyph.map_or(line.end_byte, |glyph| glyph.byte)
}

#[cfg(test)]
#[path = "tests/layout.rs"]
mod tests;
