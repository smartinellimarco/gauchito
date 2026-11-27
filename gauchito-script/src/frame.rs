use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;
use ratatui::buffer::Buffer as Cells;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

use unicode_segmentation::UnicodeSegmentation;

use crate::Host;
use crate::display::{Glyph, grapheme_width, layout, pieces};
use crate::lua::{LuaBuffer, clusters, tab_width};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub x: u16,
    pub y: u16,
    pub shape: CursorShape,
}

// What the host draws on: the terminal, kept behind this so the script crate never owns it.
pub trait Screen {
    fn size(&self) -> anyhow::Result<(u16, u16)>;
    fn draw(&mut self, cells: &Cells, cursor: Option<Cursor>) -> anyhow::Result<()>;
    fn mouse(&mut self, on: bool) -> anyhow::Result<()>;
    // Gives the terminal back and stops the process; returns once it goes on.
    fn suspend(&mut self) -> anyhow::Result<()>;
    // Whether the terminal draws a whole grapheme in one cell or two; if not, each code point.
    fn clusters(&self) -> bool;
}

// A frame and the regions cut from it share one canvas. `area` is where a region sits and how big
// it asked to be, in screen cells; `clip` is the part of it that shows, inside every region above.
pub(crate) struct LuaFrame {
    host: Rc<Host>,
    canvas: Rc<RefCell<Canvas>>,
    area: Rect,
    clip: Rect,
}

struct Canvas {
    cells: Cells,
    cursor: Option<Cursor>,
}

impl LuaFrame {
    pub(crate) fn new(host: Rc<Host>) -> LuaResult<Self> {
        let (width, height) = {
            let screen = host.screen.borrow();
            let screen = screen
                .as_ref()
                .ok_or_else(|| LuaError::runtime("frame: no terminal until the config runs"))?;
            screen.size().map_err(LuaError::external)?
        };
        let area = Rect::new(0, 0, width, height);
        let canvas = Canvas { cells: Cells::empty(area), cursor: None };
        Ok(LuaFrame { host, canvas: Rc::new(RefCell::new(canvas)), area, clip: area })
    }

    fn region(&self, x: u16, y: u16, w: u16, h: u16) -> LuaFrame {
        let area = Rect::new(self.area.x.saturating_add(x), self.area.y.saturating_add(y), w, h);
        LuaFrame {
            host: self.host.clone(),
            canvas: self.canvas.clone(),
            area,
            clip: self.clip.intersection(area),
        }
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

    // What a region cuts off is a window edge too, so a wide glyph there shows as spaces.
    fn line(&mut self, window: &Window, line: &Line, request: &LineRequest, clusters: bool) -> Option<u16> {
        let window = &Window { width: self.room(window.x, window.y, window.width), ..*window };
        for glyph in &line.glyphs {
            let left = glyph.column as i64 - request.col as i64;
            self.put_glyph(glyph, window, left, request.style_at(glyph.byte).unwrap_or_default(), clusters);
        }
        // The line break takes no columns, so a span over it paints the cell after the line.
        if let Some(style) = request.style_at(line.end_byte) {
            let left = line.end_column as i64 - request.col as i64;
            if (0..window.width as i64).contains(&left) {
                self.put(window.x + left as u16, window.y, " ", style);
            }
        }
        let left = line.column_of(request.at?) as i64 - request.col as i64;
        let visible = (0..window.width as i64).contains(&left);
        visible.then(|| window.x + left as u16)
    }
}

#[derive(Clone, Copy)]
struct Window {
    x: u16,
    y: u16,
    width: u16,
}

struct Line {
    glyphs: Vec<Glyph>,
    end_column: usize,
    end_byte: usize,
}

impl Line {
    fn column_of(&self, byte: usize) -> usize {
        let holder = self.glyphs.iter().rfind(|glyph| glyph.byte <= byte);
        match holder {
            Some(glyph) if byte < self.end_byte => glyph.column,
            _ => self.end_column,
        }
    }
}

struct LineRequest {
    col: usize,
    spans: Vec<(usize, usize, Style)>,
    at: Option<usize>,
}

impl LineRequest {
    // The spans that cover a byte patch each other in order: a later one sets what it says and keeps
    // the rest, so a match drawn over a selection is both. None when no span covers it.
    fn style_at(&self, byte: usize) -> Option<Style> {
        self.spans
            .iter()
            .filter(|(from, to, _)| (*from..*to).contains(&byte))
            .map(|(_, _, style)| *style)
            .reduce(Style::patch)
    }
}

fn shape(name: &str) -> LuaResult<CursorShape> {
    match name {
        "block" => Ok(CursorShape::Block),
        "bar" => Ok(CursorShape::Bar),
        "underline" => Ok(CursorShape::Underline),
        other => Err(LuaError::runtime(format!("unknown cursor shape: {other}"))),
    }
}

fn spans(table: Option<LuaTable>) -> LuaResult<Vec<(usize, usize, Style)>> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    table
        .sequence_values::<LuaTable>()
        .map(|span| {
            let span = span?;
            Ok((span.get("from")?, span.get("to")?, style_of(span.get("style")?)?))
        })
        .collect()
}

// { fg, bg, bold, dim, italic, underline, reverse }; a color is a name, '#rrggbb' or 0 to 255, and
// 'reset' is the terminal's. A modifier set to true adds it, false takes it off, nil leaves it.
fn style_of(table: LuaTable) -> LuaResult<Style> {
    let color = |name: &str| -> LuaResult<Option<Color>> {
        match table.get::<LuaValue>(name)? {
            LuaNil => Ok(None),
            LuaValue::Integer(n) => u8::try_from(n)
                .map(|n| Some(Color::Indexed(n)))
                .map_err(|_| LuaError::runtime(format!("{name}: a color index is 0 to 255"))),
            value => {
                let text = value.to_string()?;
                text.parse()
                    .map(Some)
                    .map_err(|_| LuaError::runtime(format!("{name}: unknown color {text}")))
            }
        }
    };
    let mut style = Style::new();
    if let Some(fg) = color("fg")? {
        style = style.fg(fg);
    }
    if let Some(bg) = color("bg")? {
        style = style.bg(bg);
    }
    for (name, modifier) in [
        ("bold", Modifier::BOLD),
        ("dim", Modifier::DIM),
        ("italic", Modifier::ITALIC),
        ("underline", Modifier::UNDERLINED),
        ("reverse", Modifier::REVERSED),
    ] {
        style = match table.get::<Option<bool>>(name)? {
            Some(true) => style.add_modifier(modifier),
            Some(false) => style.remove_modifier(modifier),
            None => style,
        };
    }
    Ok(style)
}

// The cells `f:text` takes for `text`, measured the way it draws: by grapheme, without control chars.
pub(crate) fn width(text: &str, clusters: bool) -> usize {
    text.graphemes(true)
        .filter(|g| !g.contains(char::is_control))
        .map(|g| grapheme_width(g, clusters))
        .sum()
}

type LineArguments = (
    u16,
    u16,
    u16,
    LuaUserDataRef<LuaBuffer>,
    usize,
    usize,
    usize,
    Option<LuaTable>,
    Option<usize>,
);

impl LuaUserData for LuaFrame {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("w", |_, this| Ok(this.area.width));
        fields.add_field_method_get("h", |_, this| Ok(this.area.height));
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut(
            "text",
            |lua, this, (x, y, text, style): (u16, u16, String, Option<LuaTable>)| {
                let style = style.map(style_of).transpose()?.unwrap_or_default();
                let clusters = clusters(lua);
                let room = this.room(x, y, this.area.width.saturating_sub(x));
                let mut used = 0;
                // A piece that would cross the edge stops the text, as a cut wide char would.
                for grapheme in text.graphemes(true).filter(|g| !g.contains(char::is_control)) {
                    for (symbol, width) in pieces(grapheme, clusters) {
                        if width == 0 {
                            continue;
                        }
                        if used + width as u16 > room {
                            return Ok(());
                        }
                        this.put(x + used, y, &symbol, style);
                        used += width as u16;
                    }
                }
                Ok(())
            },
        );

        methods.add_method_mut("line", |lua, this, arguments: LineArguments| {
            let (x, y, width, buf, n, col, tw, span_table, at) = arguments;
            let clusters = clusters(lua);
            let (glyphs, end_column, end_byte) =
                layout(&buf.0.borrow().text().slice(..), n, tab_width(tw)?, clusters);
            let line = Line {
                glyphs,
                end_column,
                end_byte,
            };
            let request = LineRequest {
                col,
                spans: spans(span_table)?,
                at,
            };
            Ok(this.line(&Window { x, y, width }, &line, &request, clusters))
        });

        methods.add_method("region", |_, this, (x, y, w, h): (u16, u16, u16, u16)| {
            Ok(this.region(x, y, w, h))
        });

        // A layer of style alone over what the frame shows, its symbols left as drawn.
        methods.add_method_mut("style", |_, this, style: LuaTable| {
            let style = style_of(style)?;
            let mut canvas = this.canvas.borrow_mut();
            for y in this.clip.top()..this.clip.bottom() {
                for x in this.clip.left()..this.clip.right() {
                    if let Some(cell) = canvas.cells.cell_mut(Position::new(x, y)) {
                        cell.set_style(style);
                    }
                }
            }
            Ok(())
        });

        // Styles patch what is under them, so a popup clears its rect before drawing over the text.
        methods.add_method_mut("clear", |_, this, ()| {
            let mut canvas = this.canvas.borrow_mut();
            for y in this.clip.top()..this.clip.bottom() {
                for x in this.clip.left()..this.clip.right() {
                    if let Some(cell) = canvas.cells.cell_mut(Position::new(x, y)) {
                        cell.reset();
                    }
                }
            }
            Ok(())
        });

        // A cursor where nothing of this frame shows is hidden.
        methods.add_method_mut("cursor", |_, this, (x, y, name): (u16, u16, String)| {
            let shape = shape(&name)?;
            this.canvas.borrow_mut().cursor = this.shown(x, y).map(|at| Cursor { x: at.x, y: at.y, shape });
            Ok(())
        });

        methods.add_method("draw", |_, this, ()| {
            let mut screen = this.host.screen.borrow_mut();
            let screen = screen
                .as_mut()
                .ok_or_else(|| LuaError::runtime("draw: no terminal"))?;
            let canvas = this.canvas.borrow();
            screen
                .draw(&canvas.cells, canvas.cursor)
                .map_err(LuaError::external)
        });
    }
}
