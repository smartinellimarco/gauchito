use ratatui_core::buffer::Buffer as Cells;

use crate::KeyEvent;
use crate::MouseEvent;

// What reaches the input queue from outside Lua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Signal(&'static str),
}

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

// What the host draws on: the terminal, kept behind this so the runtime never owns it.
pub trait Screen {
    fn size(&self) -> anyhow::Result<(u16, u16)>;
    fn draw(&mut self, cells: &Cells, cursor: Option<Cursor>) -> anyhow::Result<()>;
    fn mouse(&mut self, on: bool) -> anyhow::Result<()>;
    // Gives the terminal back and stops the process; returns once it goes on.
    fn suspend(&mut self) -> anyhow::Result<()>;
    // Whether the terminal draws a whole grapheme in one cell or two; if not, each code point.
    fn clusters(&self) -> bool;
}
