use ratatui_core::buffer::Buffer as Cells;

use crate::KeyEvent;
use crate::MouseEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Paste(String),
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

pub trait Screen {
    fn size(&self) -> anyhow::Result<(u16, u16)>;
    fn draw(&mut self, cells: &Cells, cursor: Option<Cursor>) -> anyhow::Result<()>;
    fn mouse(&mut self, on: bool) -> anyhow::Result<()>;
    fn suspend(&mut self) -> anyhow::Result<()>;
    fn clusters(&self) -> bool;
    fn take(&mut self) -> anyhow::Result<()>;
    fn taken(&self) -> bool;
}
