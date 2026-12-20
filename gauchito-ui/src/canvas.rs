use std::cell::RefCell;
use std::rc::Rc;

use ratatui_core::buffer::Buffer as Cells;
use ratatui_core::layout::{Position, Rect};
use ratatui_core::style::Style;

use crate::layout::{Atom, Line, atoms};
use crate::screen::{Cursor, CursorShape, Screen};

#[derive(Clone, Copy)]
pub enum Span {
    Bytes(usize, usize, Style),
    At(usize, Style),
}

pub struct Frame {
    canvas: Rc<RefCell<Canvas>>,
    area: Rect,
    clip: Rect,
}

struct Canvas {
    cells: Cells,
    cursor: Option<Cursor>,
    clusters: bool,
}

impl Frame {
    pub fn new(width: u16, height: u16, clusters: bool) -> Frame {
        let area = Rect::new(0, 0, width, height);
        let canvas = Canvas { cells: Cells::empty(area), cursor: None, clusters };

        Frame { canvas: Rc::new(RefCell::new(canvas)), area, clip: area }
    }

    pub fn width(&self) -> u16 {
        self.area.width
    }

    pub fn height(&self) -> u16 {
        self.area.height
    }

    pub fn region(&self, x: u16, y: u16, w: u16, h: u16) -> Frame {
        let area = Rect::new(self.area.x.saturating_add(x), self.area.y.saturating_add(y), w, h);

        Frame { canvas: self.canvas.clone(), area, clip: self.clip.intersection(area) }
    }

    pub fn text(&mut self, x: u16, y: u16, text: &str, style: Style) {
        let clusters = self.canvas.borrow().clusters;

        self.put_all(x as i64, y, &atoms(text, clusters), style);
    }

    pub fn line(&mut self, x: u16, y: u16, line: &Line, col: usize, spans: &[Span]) {
        let mut row = self.row(x, y);
        let spans = &painted(line, spans);

        for glyph in &line.glyphs {
            let style = style_at(spans, glyph.byte).unwrap_or_default();

            row.put_all(glyph.column as i64 - col as i64, 0, &glyph.atoms, style);
        }

        if let Some(style) = style_at(spans, line.end_byte) {
            let blank = Atom { symbol: " ".to_string(), width: 1 };

            row.put(line.end_column as i64 - col as i64, 0, &blank, style);
        }
    }

    pub fn landed(&self, x: u16, y: u16, line: &Line, col: usize, at: usize) -> Option<u16> {
        if !line.holds(at) {
            return None;
        }

        let left = line.column_of(at) as i64 - col as i64;

        self.row(x, y).shown(left, 0).map(|_| x + left as u16)
    }

    pub fn style(&mut self, style: Style) {
        let mut canvas = self.canvas.borrow_mut();

        for y in self.clip.top()..self.clip.bottom() {
            for x in self.clip.left()..self.clip.right() {
                if let Some(cell) = canvas.cells.cell_mut(Position::new(x, y)) {
                    cell.set_style(style);
                }
            }
        }
    }

    pub fn clear(&mut self) {
        let mut canvas = self.canvas.borrow_mut();

        for y in self.clip.top()..self.clip.bottom() {
            for x in self.clip.left()..self.clip.right() {
                if let Some(cell) = canvas.cells.cell_mut(Position::new(x, y)) {
                    cell.reset();
                }
            }
        }
    }

    pub fn cursor(&mut self, x: u16, y: u16, shape: CursorShape) {
        let cursor = self.shown(x as i64, y).map(|at| Cursor { x: at.x, y: at.y, shape });

        self.canvas.borrow_mut().cursor = cursor;
    }

    pub fn draw(&self, screen: &mut dyn Screen) -> anyhow::Result<()> {
        let canvas = self.canvas.borrow();

        screen.draw(&canvas.cells, canvas.cursor)
    }

    fn row(&self, x: u16, y: u16) -> Frame {
        self.region(x, y, self.area.width.saturating_sub(x), 1)
    }

    fn shown(&self, x: i64, y: u16) -> Option<Position> {
        let x = u16::try_from(self.area.x as i64 + x).ok()?;
        let at = Position::new(x, self.area.y.saturating_add(y));

        self.clip.contains(at).then_some(at)
    }

    fn put_all(&mut self, x: i64, y: u16, atoms: &[Atom], style: Style) {
        let mut x = x;

        for atom in atoms {
            self.put(x, y, atom, style);
            x += atom.width as i64;
        }
    }

    // The one place that writes and clips: an atom cut by an edge leaves blank the cells of it that
    // show.
    fn put(&mut self, x: i64, y: u16, atom: &Atom, style: Style) {
        let end = x + atom.width as i64;
        let cut = (x..end).any(|x| self.shown(x, y).is_none());
        let (symbol, end) = if cut { (" ", end) } else { (atom.symbol.as_str(), x + 1) };

        for x in x..end {
            if let Some(at) = self.shown(x, y) {
                self.canvas.borrow_mut().cells[at].set_symbol(symbol).set_style(style);
            }
        }
    }
}

fn painted(line: &Line, spans: &[Span]) -> Vec<(usize, usize, Style)> {
    let mut out = Vec::new();

    for &span in spans {
        match span {
            Span::Bytes(from, to, style) => out.push((from, to, style)),
            Span::At(position, style) if line.holds(position) => {
                let cell = line.cell_of(position);

                out.push((cell, cell + 1, style));
            }
            Span::At(..) => {}
        }
    }

    out
}

fn style_at(spans: &[(usize, usize, Style)], byte: usize) -> Option<Style> {
    spans.iter().filter(|(from, to, _)| (*from..*to).contains(&byte)).map(|(_, _, style)| *style).reduce(Style::patch)
}
