use std::cell::Cell;
use std::io::{self, IsTerminal, Write, stdout};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::{Cursor, CursorShape, Input, Screen};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Position, Rect};
use ratatui_termina::TerminaBackend;
use termina::escape::csi::{Csi, Cursor as Move, DecModeSetting, DecPrivateMode, DecPrivateModeCode, Device, Mode};
use termina::event::KeyEventKind;
use termina::style::CursorStyle;
use termina::{Event, EventReader, PlatformTerminal, Terminal as _};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc::UnboundedSender;

const SAVE_CURSOR: &str = "\x1b7";
const RESTORE_CURSOR: &str = "\x1b8";
const ERASE_BELOW: &str = "\x1b[J";

const MOUSE: [DecPrivateModeCode; 5] = [
    DecPrivateModeCode::MouseTracking,
    DecPrivateModeCode::ButtonEventMouse,
    DecPrivateModeCode::AnyEventMouse,
    DecPrivateModeCode::RXVTMouse,
    DecPrivateModeCode::SGRMouse,
];

type Drawn = ratatui_core::terminal::Terminal<TerminaBackend<PlatformTerminal>>;

pub struct Terminal {
    idle: Option<PlatformTerminal>,
    inner: Option<Drawn>,
    input: UnboundedSender<Input>,
    taken: Rc<Cell<bool>>,
    mouse: bool,
    clusters: bool,
    turned_on: bool,
}

pub struct Restore {
    taken: Rc<Cell<bool>>,
    turned_on: bool,
}

impl Drop for Restore {
    fn drop(&mut self) {
        if self.taken.get() {
            let _ = leave(&mut stdout(), self.turned_on);
        }
    }
}

fn set(code: DecPrivateModeCode, on: bool) -> Csi {
    let mode = DecPrivateMode::Code(code);

    if on { Csi::Mode(Mode::SetDecPrivateMode(mode)) } else { Csi::Mode(Mode::ResetDecPrivateMode(mode)) }
}

fn mouse(out: &mut impl Write, on: bool) -> io::Result<()> {
    for code in MOUSE {
        write!(out, "{}", set(code, on))?;
    }

    out.flush()
}

fn enter(out: &mut impl Write, turned_on: bool) -> io::Result<()> {
    write!(out, "{}", set(DecPrivateModeCode::ClearAndEnableAlternateScreen, true))?;
    write!(out, "{}", set(DecPrivateModeCode::ShowCursor, false))?;
    write!(out, "{}", set(DecPrivateModeCode::BracketedPaste, true))?;

    if turned_on {
        write!(out, "{}", set(DecPrivateModeCode::GraphemeClustering, true))?;
    }

    out.flush()
}

fn leave(out: &mut impl Write, turned_on: bool) -> io::Result<()> {
    write!(out, "{}", Csi::Cursor(Move::CursorStyle(CursorStyle::Default)))?;
    write!(out, "{}", set(DecPrivateModeCode::ShowCursor, true))?;
    write!(out, "{}", set(DecPrivateModeCode::BracketedPaste, false))?;
    mouse(out, false)?;

    if turned_on {
        write!(out, "{}", set(DecPrivateModeCode::GraphemeClustering, false))?;
    }

    write!(out, "{}", set(DecPrivateModeCode::ClearAndEnableAlternateScreen, false))?;

    out.flush()
}

fn clusters(terminal: &mut PlatformTerminal) -> io::Result<(bool, bool)> {
    let query = Csi::Mode(Mode::QueryDecPrivateMode(DecPrivateMode::Code(DecPrivateModeCode::GraphemeClustering)));
    let report = Csi::Cursor(Move::RequestActivePositionReport);
    let attributes = Csi::Device(Device::RequestPrimaryDeviceAttributes);

    write!(terminal, "{query}{SAVE_CURSOR}{report}👍🏽{report}{RESTORE_CURSOR}{ERASE_BELOW}{attributes}")?;
    terminal.flush()?;

    let mut setting = None;
    let mut reports = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(1);

    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if !terminal.poll(Event::is_escape, Some(left))? {
            break;
        }

        match terminal.read(Event::is_escape)? {
            Event::Csi(Csi::Mode(Mode::ReportDecPrivateMode { setting: found, .. })) => setting = Some(found),
            Event::Csi(Csi::Cursor(Move::ActivePositionReport { line, col })) => reports.push((line.get(), col.get())),
            Event::Csi(Csi::Device(Device::DeviceAttributes(_))) => break,
            _ => {}
        }
    }

    let one_cluster = match reports.as_slice() {
        [before, after] => before.0 == after.0 && before.1 + 2 == after.1,
        _ => false,
    };

    Ok(match setting {
        Some(DecModeSetting::Set | DecModeSetting::PermanentlySet) => (true, false),
        Some(DecModeSetting::Reset) => (true, true),
        _ => (one_cluster, false),
    })
}

pub fn new(input: UnboundedSender<Input>) -> anyhow::Result<Option<(Terminal, Restore)>> {
    if !stdout().is_terminal() {
        return Ok(None);
    }

    let mut terminal = PlatformTerminal::new()?;

    terminal.enter_raw_mode()?;

    let (clusters, turned_on) = clusters(&mut terminal)?;

    terminal.enter_cooked_mode()?;

    let taken = Rc::new(Cell::new(false));
    let screen =
        Terminal { idle: Some(terminal), inner: None, input, taken: taken.clone(), mouse: false, clusters, turned_on };

    Ok(Some((screen, Restore { taken, turned_on })))
}

impl Terminal {
    fn drawn(&mut self) -> &mut Drawn {
        self.inner.as_mut().expect("the terminal is taken before it is used")
    }
}

impl Screen for Terminal {
    fn clusters(&self) -> bool {
        self.clusters
    }

    fn take(&mut self) -> anyhow::Result<()> {
        let Some(mut terminal) = self.idle.take() else { return Ok(()) };
        let turned_on = self.turned_on;

        terminal.enter_raw_mode()?;
        enter(&mut terminal, turned_on)?;
        terminal.set_panic_hook(move |out| {
            let _ = leave(out, turned_on);
        });
        self.taken.set(true);

        read_keys(terminal.event_reader(), self.input.clone());

        self.inner = Some(ratatui_core::terminal::Terminal::new(TerminaBackend::new(terminal))?);

        Ok(())
    }

    fn taken(&self) -> bool {
        self.taken.get()
    }

    fn size(&self) -> anyhow::Result<(u16, u16)> {
        let size = self.inner.as_ref().expect("the terminal is taken before it is used").size()?;

        Ok((size.width, size.height))
    }

    fn mouse(&mut self, on: bool) -> anyhow::Result<()> {
        mouse(self.drawn().backend_mut(), on)?;
        self.mouse = on;

        Ok(())
    }

    fn suspend(&mut self) -> anyhow::Result<()> {
        let (turned_on, with_mouse) = (self.turned_on, self.mouse);
        let backend = self.drawn().backend_mut();

        leave(backend, turned_on)?;
        backend.terminal_mut().enter_cooked_mode()?;

        rustix::process::kill_current_process_group(rustix::process::Signal::TSTP)?;

        backend.terminal_mut().enter_raw_mode()?;
        enter(backend, turned_on)?;

        if with_mouse {
            mouse(backend, true)?;
        }

        let size = self.drawn().size()?;

        self.drawn().resize(Rect::new(0, 0, size.width, size.height))?;
        self.drawn().hide_cursor()?;

        Ok(())
    }

    fn draw(&mut self, cells: &Buffer, cursor: Option<Cursor>) -> anyhow::Result<()> {
        self.drawn().draw(|frame| {
            let area = cells.area.intersection(frame.area());

            for position in area.positions() {
                frame.buffer_mut()[position] = cells[position].clone();
            }

            if let Some(cursor) = cursor {
                frame.set_cursor_position(Position::new(cursor.x, cursor.y));
            }
        })?;

        if let Some(cursor) = cursor {
            let backend = self.drawn().backend_mut();

            write!(backend, "{}", Csi::Cursor(Move::CursorStyle(cursor_style(cursor.shape))))?;
            backend.flush()?;
        }

        Ok(())
    }
}

fn cursor_style(shape: CursorShape) -> CursorStyle {
    match shape {
        CursorShape::Block => CursorStyle::SteadyBlock,
        CursorShape::Bar => CursorStyle::SteadyBar,
        CursorShape::Underline => CursorStyle::SteadyUnderline,
    }
}

fn read_keys(reader: EventReader, input: UnboundedSender<Input>) {
    std::thread::spawn(move || {
        while let Ok(event) = reader.read(|_| true) {
            let next = match event {
                Event::Key(key) if key.kind == KeyEventKind::Press => Input::Key(key),
                Event::Mouse(mouse) => Input::Mouse(mouse),
                Event::WindowResized(size) => Input::Resize(size.cols, size.rows),
                Event::Paste(text) => Input::Paste(text),
                _ => continue,
            };
            let _ = input.send(next);
        }
    });
}

pub fn watch_signals(input: UnboundedSender<Input>) -> anyhow::Result<()> {
    let mut term = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;

    tokio::task::spawn_local(async move {
        loop {
            let name = tokio::select! {
                _ = term.recv() => "term",
                _ = hangup.recv() => "hup",
            };
            let _ = input.send(Input::Signal(name));
        }
    });

    Ok(())
}
