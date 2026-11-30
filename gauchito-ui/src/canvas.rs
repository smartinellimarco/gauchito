use std::cell::RefCell;
use std::rc::Rc;

use ratatui_core::buffer::Buffer as Cells;
use ratatui_core::layout::{Position, Rect};
use ratatui_core::style::Style;
use ropey::RopeSlice;
use unicode_segmentation::UnicodeSegmentation;

use gauchito_core::movement::last_navigable_line;

use crate::layout::{Glyph, layout, pieces};
use crate::screen::{Cursor, CursorShape, Screen};

// A frame and the regions cut from it share one canvas. `area` is where a region sits and how big
// it asked to be, in screen cells; `clip` is the part of it that shows, inside every region above.
pub struct Frame {
    canvas: Rc<RefCell<Canvas>>,
    area: Rect,
    clip: Rect,
}

struct Canvas {
    cells: Cells,
    cursor: Option<Cursor>,
    // Whether the terminal draws a whole grapheme in one cell or two; if not, each code point.
    clusters: bool,
}

#[derive(Clone, Copy)]
struct Window {
    x: u16,
    y: u16,
    width: u16,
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

    // A piece that would cross the edge stops the text, as a cut wide char would.
    pub fn text(&mut self, x: u16, y: u16, text: &str, style: Style) {
        let clusters = self.canvas.borrow().clusters;
        let room = self.room(x, y, self.area.width.saturating_sub(x));
        let mut used = 0;

        for grapheme in text.graphemes(true).filter(|g| !g.contains(char::is_control)) {
            for (symbol, width) in pieces(grapheme, clusters) {
                if width == 0 {
                    continue;
                }
                if used + width as u16 > room {
                    return;
                }
                self.put(x + used, y, &symbol, style);
                used += width as u16;
            }
        }
    }

    // Line `n` of `text` from `x` to the frame's edge, from screen column `col`; past the last line it
    // draws nothing. Answers the x where byte `at` landed, when it is on the line and shows. What a
    // region cuts off is a window edge too, so a wide glyph there shows as spaces.
    #[allow(clippy::too_many_arguments)]
    pub fn line(
        &mut self,
        x: u16,
        y: u16,
        text: &RopeSlice,
        n: usize,
        col: usize,
        tab_width: usize,
        spans: &[(usize, usize, Style)],
        at: Option<usize>,
    ) -> Option<u16> {
        if n > last_navigable_line(text) {
            return None;
        }

        let clusters = self.canvas.borrow().clusters;
        let line = layout(text, n, tab_width, clusters);
        let window = Window { x, y, width: self.room(x, y, self.area.width.saturating_sub(x)) };

        for glyph in &line.glyphs {
            let left = glyph.column as i64 - col as i64;
            self.put_glyph(glyph, &window, left, style_at(spans, glyph.byte).unwrap_or_default(), clusters);
        }

        // The line break takes no columns, so a span over it paints the cell after the line.
        if let Some(style) = style_at(spans, line.end_byte) {
            let left = line.end_column as i64 - col as i64;
            if (0..window.width as i64).contains(&left) {
                self.put(window.x + left as u16, window.y, " ", style);
            }
        }

        let at = at.filter(|at| line.holds(*at))?;
        let left = line.column_of(at) as i64 - col as i64;
        let visible = (0..window.width as i64).contains(&left);

        visible.then(|| window.x + left as u16)
    }

    // A layer of style alone over what the frame shows, its symbols left as drawn.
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

    // Styles patch what is under them, so a popup clears its rect before drawing over the text.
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

    // A cursor where nothing of this frame shows is hidden.
    pub fn cursor(&mut self, x: u16, y: u16, shape: CursorShape) {
        let cursor = self.shown(x, y).map(|at| Cursor { x: at.x, y: at.y, shape });

        self.canvas.borrow_mut().cursor = cursor;
    }

    pub fn draw(&self, screen: &mut dyn Screen) -> anyhow::Result<()> {
        let canvas = self.canvas.borrow();

        screen.draw(&canvas.cells, canvas.cursor)
    }

    // Cell `x`, `y` of this frame on the screen, when it shows.
    fn shown(&self, x: u16, y: u16) -> Option<Position> {
        let at = Position::new(self.area.x.saturating_add(x), self.area.y.saturating_add(y));
        self.clip.contains(at).then_some(at)
    }

    // How many cells from `x` on row `y` show, at most `w`.
    fn room(&self, x: u16, y: u16, w: u16) -> u16 {
        match self.shown(x, y) {
            Some(at) => w.min(self.clip.right() - at.x),
            None => 0,
        }
    }

    // The style patches the cell's: what it leaves out stays as drawn before.
    fn put(&mut self, x: u16, y: u16, symbol: &str, style: Style) {
        let Some(at) = self.shown(x, y) else { return };
        if let Some(cell) = self.canvas.borrow_mut().cells.cell_mut(at) {
            cell.set_symbol(symbol).set_style(style);
        }
    }

    // `left` is where the glyph lands, relative to the window; negative when `col` cuts it.
    fn put_glyph(&mut self, glyph: &Glyph, window: &Window, left: i64, style: Style, clusters: bool) {
        let fits = left >= 0 && left + glyph.width as i64 <= window.width as i64;
        if !glyph.spelled_out && fits {
            let mut x = window.x + left as u16;
            for (symbol, width) in pieces(&glyph.shown, clusters) {
                self.put(x, window.y, &symbol, style);
                x += width as u16;
            }
            return;
        }
        // A glyph that isn't spelled out can't be cut, so what the window's edge leaves shows as spaces.
        let mut symbols = glyph.shown.chars().filter(|_| glyph.spelled_out);
        for offset in 0..glyph.width as i64 {
            let symbol = symbols.next().unwrap_or(' ');
            let cell = left + offset;
            if (0..window.width as i64).contains(&cell) {
                let x = window.x + cell as u16;
                self.put(x, window.y, symbol.encode_utf8(&mut [0; 4]), style);
            }
        }
    }
}

// The spans that cover a byte patch each other in order: a later one sets what it says and keeps the
// rest, so a match drawn over a selection is both. None when no span covers it.
fn style_at(spans: &[(usize, usize, Style)], byte: usize) -> Option<Style> {
    spans.iter().filter(|(from, to, _)| (*from..*to).contains(&byte)).map(|(_, _, style)| *style).reduce(Style::patch)
}
