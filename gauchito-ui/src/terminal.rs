use std::io::{self, IsTerminal, Write, stdout};
use std::time::{Duration, Instant};

use crate::{Cursor, CursorShape, Input, Screen};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Position, Rect};
use ratatui_termina::TerminaBackend;
use termina::escape::csi::{
    Csi, Cursor as Move, DecModeSetting, DecPrivateMode, DecPrivateModeCode, Device, Edit, EraseInLine, Mode,
};
use termina::event::KeyEventKind;
use termina::style::CursorStyle;
use termina::{Event, EventReader, OneBased, PlatformTerminal, Terminal as _};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc::UnboundedSender;

const MOUSE: [DecPrivateModeCode; 5] = [
    DecPrivateModeCode::MouseTracking,
    DecPrivateModeCode::ButtonEventMouse,
    DecPrivateModeCode::AnyEventMouse,
    DecPrivateModeCode::RXVTMouse,
    DecPrivateModeCode::SGRMouse,
];

// Taken over at start, so keys typed while the config does something slow arrive as keys and never
// echo.
pub struct Terminal {
    inner: ratatui_core::terminal::Terminal<TerminaBackend<PlatformTerminal>>,
    // Turned back on after a suspend.
    mouse: bool,
    clusters: bool,
    // Set when gau turned mode 2027 on, so every way out turns it off again.
    turned_on: bool,
}

// Puts the terminal back when the run ends, on a return and on an error alike.
pub struct Restore {
    turned_on: bool,
}

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = leave(&mut stdout(), self.turned_on);
    }
}

fn set(code: DecPrivateModeCode, on: bool) -> Csi {
    let mode = DecPrivateMode::Code(code);
    if on {
        Csi::Mode(Mode::SetDecPrivateMode(mode))
    } else {
        Csi::Mode(Mode::ResetDecPrivateMode(mode))
    }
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
    if turned_on {
        write!(out, "{}", set(DecPrivateModeCode::GraphemeClustering, true))?;
    }
    out.flush()
}

// Fails only once stdout is gone, and then nothing can be restored. A terminal left capturing the
// mouse can't select text, so capture is turned off whether the config turned it on or not.
fn leave(out: &mut impl Write, turned_on: bool) -> io::Result<()> {
    write!(out, "{}", Csi::Cursor(Move::CursorStyle(CursorStyle::Default)))?;
    write!(out, "{}", set(DecPrivateModeCode::ShowCursor, true))?;
    mouse(out, false)?;
    if turned_on {
        write!(out, "{}", set(DecPrivateModeCode::GraphemeClustering, false))?;
    }
    write!(out, "{}", set(DecPrivateModeCode::ClearAndEnableAlternateScreen, false))?;
    out.flush()
}

// Whether the terminal draws a grapheme in one cell group, and whether gau turned mode 2027 on for
// it. One that knows mode 2027 (Terminal Unicode Core) says so, and gau turns the mode on when it is
// off. One that doesn't is measured: 👍🏽 at the corner, then where the cursor ended, then the line
// cleared. DA1 goes last since every terminal answers it, so the replies are read up to it and
// nothing waits out a timeout.
fn clusters(terminal: &mut PlatformTerminal) -> io::Result<(bool, bool)> {
    let query = Csi::Mode(Mode::QueryDecPrivateMode(DecPrivateMode::Code(DecPrivateModeCode::GraphemeClustering)));
    let corner = Csi::Cursor(Move::Position { line: OneBased::from_zero_based(0), col: OneBased::from_zero_based(0) });
    let report = Csi::Cursor(Move::RequestActivePositionReport);
    let clear = Csi::Edit(Edit::EraseInLine(EraseInLine::EraseLine));
    let attributes = Csi::Device(Device::RequestPrimaryDeviceAttributes);
    write!(terminal, "{query}{corner}👍🏽{report}{corner}{clear}{attributes}")?;
    terminal.flush()?;

    let mut setting = None;
    let mut column = None;
    // A second covers a slow ssh round trip; a terminal that never answers DA1 is measured as wcwidth.
    let deadline = Instant::now() + Duration::from_secs(1);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if !terminal.poll(Event::is_escape, Some(left))? {
            break;
        }

        match terminal.read(Event::is_escape)? {
            Event::Csi(Csi::Mode(Mode::ReportDecPrivateMode { setting: found, .. })) => setting = Some(found),
            Event::Csi(Csi::Cursor(Move::ActivePositionReport { col, .. })) => column = Some(col.get()),
            Event::Csi(Csi::Device(Device::DeviceAttributes(_))) => break,
            _ => {}
        }
    }

    Ok(match setting {
        Some(DecModeSetting::Set | DecModeSetting::PermanentlySet) => (true, false),
        Some(DecModeSetting::Reset) => (true, true),
        _ => (column == Some(3), false),
    })
}

// When stdout isn't a terminal gau never touches it, and a config that runs without a screen keeps
// working there.
pub fn new(input: UnboundedSender<Input>) -> anyhow::Result<Option<(Terminal, Restore)>> {
    if !stdout().is_terminal() {
        return Ok(None);
    }

    let mut terminal = PlatformTerminal::new()?;
    terminal.enter_raw_mode()?;
    let (clusters, turned_on) = clusters(&mut terminal)?;
    enter(&mut terminal, turned_on)?;
    terminal.set_panic_hook(move |out| {
        let _ = leave(out, turned_on);
    });

    read_keys(terminal.event_reader(), input);

    let inner = ratatui_core::terminal::Terminal::new(TerminaBackend::new(terminal))?;
    Ok(Some((Terminal { inner, mouse: false, clusters, turned_on }, Restore { turned_on })))
}

impl Screen for Terminal {
    fn clusters(&self) -> bool {
        self.clusters
    }

    fn size(&self) -> anyhow::Result<(u16, u16)> {
        let size = self.inner.size()?;
        Ok((size.width, size.height))
    }

    fn mouse(&mut self, on: bool) -> anyhow::Result<()> {
        mouse(self.inner.backend_mut(), on)?;
        self.mouse = on;
        Ok(())
    }

    // The whole process group stops, as a shell's ctrl-z does, so what the config runs stops too.
    // It goes on here once the shell continues it, and the next draw repaints every cell.
    fn suspend(&mut self) -> anyhow::Result<()> {
        let backend = self.inner.backend_mut();
        leave(backend, self.turned_on)?;
        backend.terminal_mut().enter_cooked_mode()?;

        rustix::process::kill_current_process_group(rustix::process::Signal::TSTP)?;

        backend.terminal_mut().enter_raw_mode()?;
        enter(backend, self.turned_on)?;
        if self.mouse {
            mouse(backend, true)?;
        }

        let size = self.inner.size()?;
        self.inner.resize(Rect::new(0, 0, size.width, size.height))?;
        self.inner.hide_cursor()?;
        Ok(())
    }

    fn draw(&mut self, cells: &Buffer, cursor: Option<Cursor>) -> anyhow::Result<()> {
        self.inner.draw(|frame| {
            // The terminal may have changed size since the config built the frame.
            let area = cells.area.intersection(frame.area());
            for position in area.positions() {
                frame.buffer_mut()[position] = cells[position].clone();
            }
            if let Some(cursor) = cursor {
                frame.set_cursor_position(Position::new(cursor.x, cursor.y));
            }
        })?;
        if let Some(cursor) = cursor {
            let backend = self.inner.backend_mut();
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

// Stops when the terminal is gone: its input reads end-of-file and `read` fails.
fn read_keys(reader: EventReader, input: UnboundedSender<Input>) {
    std::thread::spawn(move || {
        while let Ok(event) = reader.read(|_| true) {
            let next = match event {
                Event::Key(key) if key.kind == KeyEventKind::Press => Input::Key(key),
                Event::Mouse(mouse) => Input::Mouse(mouse),
                Event::WindowResized(size) => Input::Resize(size.cols, size.rows),
                _ => continue,
            };
            // Fails only once the runtime is gone, and then nobody reads.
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
