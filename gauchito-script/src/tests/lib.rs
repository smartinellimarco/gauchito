use std::path::PathBuf;
use std::time::Duration;

use gauchito_ui::{Cursor, CursorShape, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::*;

mod engines;
mod files;
mod frame;
mod host;
mod lua;
mod machine;
mod marks;
mod undo;

fn run<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(tokio::task::LocalSet::new().run_until(f))
}

// Resumes whatever is ready until no work is in flight and nothing woke the host for a while: a
// read on a loaded machine takes longer than any quiet window, and sent keys arrive inside one.
async fn settle(rt: &ScriptRuntime) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        rt.run_ready();
        if rt.done() || rt.host.error.borrow().is_some() {
            return;
        }
        if busy(&rt.host) {
            if tokio::time::timeout_at(deadline, rt.woken()).await.is_err() {
                panic!("the host was still busy after 5s");
            }
        } else if tokio::time::timeout(Duration::from_millis(20), rt.woken()).await.is_err() {
            return;
        }
    }
}

// Work the host finishes on its own: an answer to hand over, a wait it spawned, a save, a timeout.
// A 'changed' that watches its folder waits on the world, as a key does.
fn busy(host: &Host) -> bool {
    let watching = host.files.watcher.borrow().as_ref().map_or(0, |watcher| watcher.watching());

    !host.ready.borrow().is_empty()
        || host.tasks.borrow().len() > watching
        || host.files.writing.get() > 0
        || host.reader.borrow().as_ref().is_some_and(|r| r.timer.is_some())
}

fn eval<T: FromLuaMulti>(rt: &ScriptRuntime, source: &str) -> T {
    rt.lua.load(source).set_environment(rt.env.clone()).eval().unwrap()
}

struct Keys(mpsc::UnboundedSender<Input>);

impl Keys {
    fn send(&self, key: KeyEvent) -> Result<(), mpsc::error::SendError<Input>> {
        self.0.send(Input::Key(key))
    }
}

fn runtime(argv: Vec<String>) -> (ScriptRuntime, Keys) {
    let (keys, rx) = mpsc::unbounded_channel();
    (ScriptRuntime::new(argv, rx).unwrap(), Keys(keys))
}

#[derive(Default)]
struct Shown {
    symbols: String,
    reversed: Vec<usize>,
    styles: Vec<gauchito_ui::Style>,
    cursor: Option<Cursor>,
}

type Drawn = Rc<RefCell<Vec<Shown>>>;

// What was drawn, and whether it clusters graphemes as a terminal with mode 2027 does.
struct FakeScreen(Drawn, bool);

impl Screen for FakeScreen {
    fn size(&self) -> anyhow::Result<(u16, u16)> {
        Ok((10, 2))
    }

    fn clusters(&self) -> bool {
        self.1
    }

    fn draw(&mut self, cells: &gauchito_ui::Cells, cursor: Option<Cursor>) -> anyhow::Result<()> {
        let content = cells.content();
        let reversed = (0..content.len()).filter(|at| content[*at].modifier.contains(gauchito_ui::Modifier::REVERSED));
        self.0.borrow_mut().push(Shown {
            symbols: content.iter().map(|cell| cell.symbol()).collect(),
            reversed: reversed.collect(),
            styles: content.iter().map(|cell| cell.style()).collect(),
            cursor,
        });
        Ok(())
    }

    fn mouse(&mut self, _on: bool) -> anyhow::Result<()> {
        Ok(())
    }

    fn suspend(&mut self) -> anyhow::Result<()> {
        self.0.borrow_mut().push(Shown { symbols: "suspended".into(), ..Shown::default() });
        Ok(())
    }
}

fn boot(rt: &ScriptRuntime, source: &str) -> anyhow::Result<()> {
    rt.load(source)?;
    rt.start(Some(Box::new(FakeScreen(Drawn::default(), true))))
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

const EDITOR: &str = r#"
        buf = gauchito.buf.new()
        local sel = gauchito.selection.new(buf)
        return function()
            while true do
                local key = coroutine.yield({ 'input' })
                local head = sel.ranges[sel.primary].head
                if key.code == 'esc' then
                    return
                elseif key.code == 'char' then
                    buf:apply({ gauchito.splice.new(head, head, key.ch) }, sel)
                elseif key.code == 'backspace' then
                    buf:apply({ gauchito.splice.new(buf:left(head), head, '') }, sel)
                elseif key.code == 'left' then
                    local p = buf:left(head)
                    sel:set({ { anchor = p, head = p } })
                end
            end
        end
    "#;

// One folder per call: tests that share a name run in parallel and would remove each other's.
fn scratch_dir(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("gauchito-script-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// Real file system events, which FSEvents can be slow to deliver.
async fn until_done(rt: &ScriptRuntime) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while !rt.done() && rt.host.error.borrow().is_none() {
        rt.run_ready();
        if rt.done() {
            return;
        }
        if tokio::time::timeout_at(deadline, rt.woken()).await.is_err() {
            panic!("the config was still waiting after 2s");
        }
    }
}
