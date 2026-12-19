use std::path::PathBuf;
use std::time::Duration;

use gauchito_ui::{Cursor, CursorShape, KeyCode, KeyEvent, Modifiers, MouseButton, MouseEvent, MouseEventKind};

use super::*;

mod api;
mod configs;
mod docs;
mod objects;
mod reference;
mod requests;
mod scheduler;

impl ScriptRuntime {
    fn done(&self) -> bool {
        self.host.scheduler.outcome() == Some(Ok(()))
    }

    fn error(&self) -> Option<String> {
        self.host.scheduler.outcome()?.err()
    }
}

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
        if rt.host.scheduler.outcome().is_some() {
            return;
        }
        if busy(&rt.host) {
            if tokio::time::timeout_at(deadline, rt.host.scheduler.woken()).await.is_err() {
                panic!("the host was still busy after 5s");
            }
        } else if tokio::time::timeout(Duration::from_millis(20), rt.host.scheduler.woken()).await.is_err() {
            return;
        }
    }
}

// Work the host finishes on its own: an answer to hand over, a wait it spawned, a save, a timeout.
// A 'changed' that watches its folder waits on the world, as a reader of a mailbox does.
fn busy(host: &Host) -> bool {
    let watching = host.files.watcher.borrow().as_ref().map_or(0, |watcher| watcher.watching());

    host.scheduler.pending() > watching + crate::mailbox::tests::waiting() || host.files.writing()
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

    fn take(&mut self) -> anyhow::Result<()> {
        Ok(())
    }

    fn taken(&self) -> bool {
        true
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
    rt.start(Some(Box::new(FakeScreen(Drawn::default(), true))))?;
    rt.run_ready();
    Ok(())
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), Modifiers::NONE)
}

const EDITOR: &str = r#"
        buf = gauchito.buffer()
        local sel = gauchito.selection(buf)
        return function()
            while true do
                local key = coroutine.yield({ 'input' })
                local head = sel.ranges[sel.primary].head
                if key.code == 'esc' then
                    return
                elseif key.code == 'char' then
                    local _, edits = buf:apply({ gauchito.splice(head, head, key.ch) })
                    sel:set({ { anchor = edits[1].new_to, head = edits[1].new_to } })
                elseif key.code == 'backspace' then
                    buf:apply({ gauchito.splice(buf:left(head), head, '') })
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
    while rt.host.scheduler.outcome().is_none() {
        rt.run_ready();
        if rt.host.scheduler.outcome().is_some() {
            return;
        }
        if tokio::time::timeout_at(deadline, rt.host.scheduler.woken()).await.is_err() {
            panic!("the config was still waiting after 2s");
        }
    }
}

fn boot_drawing(rt: &ScriptRuntime, source: &str) -> Drawn {
    boot_on(rt, source, true)
}

fn boot_on(rt: &ScriptRuntime, source: &str, clusters: bool) -> Drawn {
    let drawn = Drawn::default();
    rt.load(source).unwrap();
    rt.start(Some(Box::new(FakeScreen(drawn.clone(), clusters)))).unwrap();
    rt.run_ready();
    drawn
}

#[test]
fn a_missing_config_is_an_error() {
    let (rt, _keys) = runtime(vec![]);
    let err = rt.load_config(Path::new("/nonexistent/init.lua")).unwrap_err();
    assert!(err.to_string().starts_with("no config at /nonexistent/init.lua"), "{err}");
}

#[test]
fn a_config_that_returns_no_function_is_done_once_loaded() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "").unwrap();
        assert!(rt.done());
    })
}

#[test]
fn keys_edit_the_buffer_through_the_returned_function() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(&rt, EDITOR).unwrap();
        for c in "añb".chars() {
            keys.send(key(c)).unwrap();
        }
        keys.send(KeyEvent::new(KeyCode::Left, Modifiers::NONE)).unwrap();
        keys.send(KeyEvent::new(KeyCode::Backspace, Modifiers::NONE)).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return buf:slice(0, buf:len())"), "ab");
        assert!(!rt.done());

        keys.send(KeyEvent::new(KeyCode::Escape, Modifiers::NONE)).unwrap();
        settle(&rt).await;
        assert!(rt.done());
    })
}
