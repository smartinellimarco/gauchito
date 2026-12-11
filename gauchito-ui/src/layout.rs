use ropey::RopeSlice;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use gauchito_core::movement::{LINES, last_navigable_line, line_of, line_start};

#[derive(Debug, PartialEq, Eq)]
pub struct Glyph {
    pub byte: usize,
    pub column: usize,
    pub width: usize,
    pub shown: String,
    pub spelled_out: bool,
}

pub fn grapheme_width(grapheme: &str, clusters: bool) -> usize {
    if clusters { grapheme.width() } else { grapheme.chars().map(|c| c.width().unwrap_or(0)).sum() }
}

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

    pub fn column_of(&self, byte: usize) -> usize {
        self.glyph_at(byte).map_or(self.end_column, |glyph| glyph.column)
    }

    pub fn cell_of(&self, byte: usize) -> usize {
        self.glyph_at(byte).map_or(self.end_byte, |glyph| glyph.byte)
    }

    pub fn byte_at(&self, column: usize) -> usize {
        let glyph = self.glyphs.iter().find(|glyph| column < glyph.column + glyph.width);

        glyph.map_or(self.end_byte, |glyph| glyph.byte)
    }

    fn glyph_at(&self, byte: usize) -> Option<&Glyph> {
        if byte >= self.end_byte {
            return None;
        }

        let after = self.glyphs.partition_point(|glyph| glyph.byte <= byte);

        self.glyphs[..after].last()
    }
}

pub fn layout(text: &RopeSlice, line: usize, tab_width: usize, clusters: bool) -> Line {
    let start = line_start(text, line);
    let content = text.line(line, LINES).to_string();
    let content = content.trim_end_matches(['\n', '\r']);

    let mut glyphs = Vec::new();
    let mut column = 0;

    for (offset, grapheme) in content.grapheme_indices(true) {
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

fn last_position(text: &RopeSlice, line: usize) -> usize {
    if line == last_navigable_line(text) {
        return text.len();
    }

    line_start(text, line + 1) - 1
}

fn spelled(grapheme: &str, column: usize, tab_width: usize, clusters: bool) -> Option<String> {
    match grapheme.as_bytes() {
        [b'\t'] => Some(" ".repeat(tab_width - column % tab_width)),
        [b @ 0..=0x1f] => Some(format!("^{}", (b + 0x40) as char)),
        [0x7f] => Some("^?".to_string()),
        _ if grapheme_width(grapheme, clusters) == 0 => Some(code_points(grapheme)),
        _ => None,
    }
}

fn code_points(grapheme: &str) -> String {
    grapheme.chars().map(|c| format!("<{:04x}>", c as u32)).collect()
}

pub fn width(text: &str, clusters: bool) -> usize {
    text.graphemes(true).filter(|g| !g.contains(char::is_control)).map(|g| grapheme_width(g, clusters)).sum()
}

pub fn column_of(text: &RopeSlice, byte: usize, tab_width: usize, clusters: bool) -> usize {
    layout(text, line_of(text, byte), tab_width, clusters).column_of(byte)
}

pub fn byte_at(text: &RopeSlice, line: usize, column: usize, tab_width: usize, clusters: bool) -> usize {
    layout(text, line.min(last_navigable_line(text)), tab_width, clusters).byte_at(column)
}

#[cfg(test)]
#[path = "tests/layout.rs"]
mod tests;
