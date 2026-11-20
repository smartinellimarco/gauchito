use std::fs::File;
use std::io::{IsTerminal, Read, Write, stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use crossterm::cursor::{SetCursorStyle, Show};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::EnterAlternateScreen;
use futures::StreamExt;
use gauchito_script::{Cursor, CursorShape, Input, Screen};
use ratatui::DefaultTerminal;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc::UnboundedSender;

// Taken over at start, so keys typed while the config does something slow arrive as keys and never
// echo. When stdout isn't a terminal gau never touches it, and a config that runs without a screen
// keeps working there.
pub struct Terminal {
    inner: Option<DefaultTerminal>,
    // Turned back on after a suspend.
    mouse: bool,
    clusters: bool,
}

// Set when gau turned mode 2027 on, so every way out turns it off again.
static TURNED_ON: AtomicBool = AtomicBool::new(false);

// Puts the terminal back when the run ends, on a return and on an error alike.
pub struct Restore(bool);

impl Drop for Restore {
    fn drop(&mut self) {
        if self.0 {
            ratatui::restore();
            restore_cursor();
        }
    }
}

// Fails only once stdout is gone, and then nothing can be restored. A terminal left capturing the
// mouse can't select text, so capture is turned off whether the config turned it on or not.
fn restore_cursor() {
    let _ = execute!(stdout(), SetCursorStyle::DefaultUserShape, Show, DisableMouseCapture);
    if TURNED_ON.load(Ordering::Relaxed) {
        let _ = write!(stdout(), "\x1b[?2027l").and_then(|()| stdout().flush());
    }
}

// Whether the terminal draws a grapheme in one cell group. One that knows mode 2027 (Terminal Unicode
// Core) says so, and gau turns the mode on when it is off. One that doesn't is measured: 👍🏽 at the
// corner, then where the cursor ended, then the line cleared. DA1 goes last since every terminal
// answers it, so the replies are read up to it and nothing waits out a timeout. The terminal is
// already raw, and keys typed in these milliseconds are read with the replies and lost.
fn clusters() -> anyhow::Result<bool> {
    let mut tty = File::options().read(true).write(true).open("/dev/tty")?;
    write!(tty, "\x1b[?2027$p\x1b[H👍🏽\x1b[6n\x1b[H\x1b[2K\x1b[c")?;
    tty.flush()?;
    let mut reply = Vec::new();
    // A second covers a slow ssh round trip; a terminal that never answers DA1 is measured as wcwidth.
    let deadline = Instant::now() + Duration::from_secs(1);
    while !replies(&reply).done {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else { break };
        let timeout = rustix::event::Timespec { tv_sec: left.as_secs() as i64, tv_nsec: left.subsec_nanos() as i64 };
        let mut fds = [rustix::event::PollFd::new(&tty, rustix::event::PollFlags::IN)];
        if rustix::event::poll(&mut fds, Some(&timeout))? == 0 {
            break;
        }
        let mut chunk = [0; 256];
        let n = tty.read(&mut chunk)?;
        reply.extend_from_slice(&chunk[..n]);
    }
    let found = replies(&reply);
    Ok(match found.mode {
        Some(1 | 3) => true,
        Some(2) => {
            write!(tty, "\x1b[?2027h")?;
            tty.flush()?;
            TURNED_ON.store(true, Ordering::Relaxed);
            true
        }
        _ => found.column == Some(3),
    })
}

// What came back: mode 2027 as DECRPM `CSI ? 2027 ; Ps $ y`, the cursor as CPR `CSI row ; col R`, and
// whether DA1 `CSI ? ... c` arrived.
#[derive(Debug, PartialEq, Eq)]
struct Replies {
    mode: Option<u8>,
    column: Option<u16>,
    done: bool,
}

fn replies(bytes: &[u8]) -> Replies {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Replies { mode: None, column: None, done: false };
    for reply in text.split('\x1b').filter_map(|r| r.strip_prefix('[')) {
        if let Some(ps) = reply.strip_prefix("?2027;").and_then(|r| r.split_once("$y")) {
            found.mode = ps.0.parse().ok();
        } else if reply.starts_with('?') && reply.contains('c') {
            found.done = true;
        } else if let Some((at, _)) = reply.split_once('R') {
            found.column = at.split_once(';').and_then(|(_, col)| col.parse().ok());
        }
    }
    found
}

pub fn new(input: UnboundedSender<Input>) -> anyhow::Result<(Terminal, Restore)> {
    if !stdout().is_terminal() {
        return Ok((Terminal { inner: None, mouse: false, clusters: true }, Restore(false)));
    }
    // Ratatui's hook restores the screen and then calls ours, so ours goes first.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_cursor();
        hook(info);
    }));
    let mut terminal = ratatui::try_init()?;
    terminal.hide_cursor()?;
    let clusters = clusters()?;
    tokio::task::spawn_local(read_keys(input));
    Ok((Terminal { inner: Some(terminal), mouse: false, clusters }, Restore(true)))
}

impl Terminal {
    fn inner(&mut self) -> anyhow::Result<&mut DefaultTerminal> {
        self.inner.as_mut().context("stdout is not a terminal")
    }
}

impl Screen for Terminal {
    fn clusters(&self) -> bool {
        self.clusters
    }

    fn size(&self) -> anyhow::Result<(u16, u16)> {
        let size = self.inner.as_ref().context("stdout is not a terminal")?.size()?;
        Ok((size.width, size.height))
    }

    fn mouse(&mut self, on: bool) -> anyhow::Result<()> {
        self.inner()?;
        if on {
            execute!(stdout(), EnableMouseCapture)?;
        } else {
            execute!(stdout(), DisableMouseCapture)?;
        }
        self.mouse = on;
        Ok(())
    }

    // The whole process group stops, as a shell's ctrl-z does, so what the config runs stops too.
    // It goes on here once the shell continues it, and the next draw repaints every cell.
    fn suspend(&mut self) -> anyhow::Result<()> {
        self.inner()?;
        ratatui::restore();
        restore_cursor();
        rustix::process::kill_current_process_group(rustix::process::Signal::TSTP)?;
        crossterm::terminal::enable_raw_mode()?;
        execute!(stdout(), EnterAlternateScreen)?;
        if self.mouse {
            execute!(stdout(), EnableMouseCapture)?;
        }
        if TURNED_ON.load(Ordering::Relaxed) {
            write!(stdout(), "\x1b[?2027h")?;
        }
        let terminal = self.inner()?;
        // `clear` asks the terminal where the cursor is, and the key reader eats the answer; a
        // resize clears and repaints everything without asking.
        let size = terminal.size()?;
        terminal.resize(Rect::new(0, 0, size.width, size.height))?;
        terminal.hide_cursor()?;
        Ok(())
    }

    fn draw(&mut self, cells: &Buffer, cursor: Option<Cursor>) -> anyhow::Result<()> {
        let terminal = self.inner()?;
        terminal.draw(|frame| {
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
            execute!(stdout(), cursor_style(cursor.shape))?;
        }
        Ok(())
    }
}

fn cursor_style(shape: CursorShape) -> SetCursorStyle {
    match shape {
        CursorShape::Block => SetCursorStyle::SteadyBlock,
        CursorShape::Bar => SetCursorStyle::SteadyBar,
        CursorShape::Underline => SetCursorStyle::SteadyUnderScore,
    }
}

// Sends fail only once the runtime is gone, and then nobody reads.
async fn read_keys(input: UnboundedSender<Input>) {
    let mut events = EventStream::new();
    while let Some(Ok(event)) = events.next().await {
        let next = match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => Input::Key(key),
            Event::Mouse(mouse) => Input::Mouse(mouse),
            Event::Resize(w, h) => Input::Resize(w, h),
            _ => continue,
        };
        let _ = input.send(next);
    }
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

#[cfg(test)]
#[path = "tests/terminal.rs"]
mod tests;
