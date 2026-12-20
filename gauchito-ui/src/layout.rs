use ropey::RopeSlice;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use gauchito_core::lines::{last_line, line_end, line_start};

// What a terminal draws as one unit, and the cells it takes. A terminal that clusters advances by
// extended grapheme cluster (https://unicode.org/reports/tr29/), and the others by each code point
// that takes room, with the ones that take none on top of it, as `wcwidth` counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atom {
    pub symbol: String,
    pub width: usize,
}

// What a cursor steps over: a grapheme, and the atoms it shows as.
#[derive(Debug, PartialEq, Eq)]
pub struct Glyph {
    pub byte: usize,
    pub column: usize,
    pub width: usize,
    pub atoms: Vec<Atom>,
}

pub fn atoms(text: &str, clusters: bool) -> Vec<Atom> {
    let mut out = Vec::new();

    for grapheme in text.graphemes(true) {
        if !grapheme.contains(char::is_control) {
            out.extend(pieces(grapheme, clusters));
        }
    }

    out
}

pub fn width(text: &str, clusters: bool) -> usize {
    total(&atoms(text, clusters))
}

fn total(atoms: &[Atom]) -> usize {
    atoms.iter().map(|atom| atom.width).sum()
}

fn pieces(grapheme: &str, clusters: bool) -> Vec<Atom> {
    let mut out: Vec<Atom> = Vec::new();

    if clusters {
        out.push(Atom { symbol: grapheme.to_string(), width: grapheme.width() });
    } else {
        for c in grapheme.chars() {
            match (c.width().unwrap_or(0), out.last_mut()) {
                (0, Some(atom)) => atom.symbol.push(c),
                (width, _) => out.push(Atom { symbol: c.to_string(), width }),
            }
        }

        for atom in &mut out {
            if atom.symbol.width() != atom.width {
                atom.symbol.truncate(atom.symbol.chars().next().map_or(0, char::len_utf8));
            }
        }
    }

    out.retain(|atom| atom.width > 0);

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
    let end = line_end(text, line);
    let content = text.slice(start..end).to_string();

    let mut glyphs = Vec::new();
    let mut column = 0;

    for (offset, grapheme) in content.grapheme_indices(true) {
        let atoms = shown(grapheme, column, tab_width, clusters);
        let width = total(&atoms);

        glyphs.push(Glyph { byte: start + offset, column, width, atoms });
        column += width;
    }

    Line { glyphs, start_byte: start, end_byte: end, last_byte: last_position(text, line), end_column: column }
}

fn last_position(text: &RopeSlice, line: usize) -> usize {
    if line == last_line(text) {
        return text.len();
    }

    line_start(text, line + 1) - 1
}

fn shown(grapheme: &str, column: usize, tab_width: usize, clusters: bool) -> Vec<Atom> {
    match grapheme.as_bytes() {
        [b'\t'] => return spelled(&" ".repeat(tab_width - column % tab_width)),
        [b @ (0..=0x1f | 0x7f)] => return spelled(&format!("^{}", (b ^ 0x40) as char)),
        _ if grapheme.contains(char::is_control) => return spelled(&code_points(grapheme)),
        _ => {}
    }

    let atoms = pieces(grapheme, clusters);

    if atoms.is_empty() { spelled(&code_points(grapheme)) } else { atoms }
}

fn spelled(ascii: &str) -> Vec<Atom> {
    ascii.chars().map(|c| Atom { symbol: c.to_string(), width: 1 }).collect()
}

fn code_points(grapheme: &str) -> String {
    grapheme.chars().map(|c| format!("<{:04x}>", c as u32)).collect()
}

#[cfg(test)]
#[path = "tests/layout.rs"]
mod tests;
