use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/content")
}

fn blocks(page: &str, fence: &str) -> String {
    let text = std::fs::read_to_string(docs().join(page)).unwrap();
    let mut code = String::new();
    let mut inside = false;

    for line in text.lines() {
        if inside && line == "```" {
            inside = false;
        } else if inside {
            code.push_str(line);
            code.push('\n');
        } else if line == fence {
            inside = true;
        }
    }

    code
}

fn config(driver: &str) -> String {
    let tutorial = std::fs::read_to_string(docs().join("tutorial.md")).unwrap();
    let (_, whole) = tutorial.split_once("## The whole file").unwrap();
    let (_, code) = whole.split_once("```lua\n").unwrap();
    let (top, _) = code.split_once("return function()").unwrap();
    let recipe = blocks("recipes/owner.md", "```lua,check").replace("local LINGER = 60000", "local LINGER = 400");

    format!(
        "{top}{recipe}return function()
            if gauchito.argv[1] == '--owner' then return owner() end
            if gauchito.argv[1] == '--bridge' then return bridge(gauchito.argv[2]) end
            local function text() return buf:slice(0, buf:len()) end
            local function wait(what)
                local event = coroutine.yield({{ 'input', only = 'owner', timeout = 5000 }})
                assert(event, 'the owner never said ' .. what)
                return event
            end
            local function until_has(part)
                while not text():find(part, 1, true) do wait(part) end
            end
            {driver}
        end\n"
    )
}

struct Machine {
    dir: PathBuf,
    init: PathBuf,
}

fn machine(name: &str, driver: &str) -> Machine {
    let dir = PathBuf::from(format!("/tmp/gau-{name}-{}", std::process::id()));
    let init = dir.join("init.lua");

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("project")).unwrap();
    std::fs::write(&init, config(driver)).unwrap();
    std::fs::write(dir.join("project/notes.txt"), "hola\n").unwrap();

    Machine { dir, init }
}

impl Machine {
    fn window(&self, args: &[&str]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_gau"))
            .arg("-c")
            .arg(&self.init)
            .arg(self.dir.join("project/notes.txt"))
            .arg(env!("CARGO_BIN_EXE_gau"))
            .args(args)
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn listening(&self) -> bool {
        let entries = std::fs::read_dir(self.dir.join("state/gauchito")).unwrap();

        entries.flatten().any(|entry| entry.file_name().to_string_lossy().ends_with(".sock"))
    }

    fn owner_left(&self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);

        while self.listening() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }

        !self.listening()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn said(window: Child) -> String {
    let out = window.wait_with_output().unwrap();

    assert_eq!(String::from_utf8_lossy(&out.stderr), "");

    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn two_windows_share_an_owner_that_starts_alone_survives_a_lost_line_and_leaves_after_them() {
    let machine = machine(
        "shared",
        r#"
        local path, gau, role = table.unpack(gauchito.argv)
        remote.gau = gau
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        if role == 'second' then
            until_has('A')
            buf:apply({ gauchito.splice(buf:len(), buf:len(), 'B') })
            assert(save_remote(path))
            return
        end

        buf:apply({ gauchito.splice(0, 0, 'A') })
        sync()
        until_has('B')

        local session = remote.session
        coroutine.yield({ 'close', remote.owner })
        buf:apply({ gauchito.splice(0, 0, 'Z') })
        sync()

        local orphans = assert(resume())
        assert(next(orphans) == nil and remote.session == session)
        local saved, why = save_remote(path)
        assert(saved == buf.version, tostring(why) .. ' ' .. text())
        coroutine.yield({ 'send', gauchito.stdio, text() })
        "#,
    );
    let first = machine.window(&["first"]);

    std::thread::sleep(Duration::from_millis(300));

    let second = machine.window(&["second"]);

    assert_eq!(said(second), "");
    assert_eq!(said(first), "ZAhola\nB");
    assert_eq!(std::fs::read_to_string(machine.dir.join("project/notes.txt")).unwrap(), "ZAhola\nB");
    assert!(machine.owner_left(), "the owner was still listening after its windows left");
}

#[test]
fn a_window_reaches_the_owner_through_a_bridge_and_asks_for_its_disk() {
    let machine = machine(
        "bridged",
        r#"
        local path, gau = table.unpack(gauchito.argv)
        local dir = path:match('^(.*)/')
        remote.via, remote.gau, remote.init = { 'env' }, gau, gauchito.config
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        buf:apply({ gauchito.splice(4, 4, ' mundo') })
        assert(save_remote(path) == buf.version)
        local first = coroutine.yield({ 'read', path })

        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra cosa\n" > "$0"', path })
        buf:apply({ gauchito.splice(0, 0, 'X') })
        local saved, why = save_remote(path)
        assert(not saved and not reload_remote(path))
        repeat until wait('ops').what == 'ops'

        local listed = mirror(dir)
        assert(ask({ 'mkdir', dir .. '/sub' }))
        repeat until wait('changes').what == 'changes'
        local again = ask({ 'walk', dir })
        local refused, no = ask({ 'run', 'true' })
        local missing, gone = open_remote(dir)

        local out = { first, text(), why, table.concat(listed, ' '), table.concat(again, ' '), no, gone }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(out, '|') })
        "#,
    );

    assert_eq!(
        said(machine.window(&[])),
        "hola mundo\n|otra cosa\n|changed on disk|notes.txt|notes.txt sub/|not allowed|is not a file"
    );
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}

#[test]
fn a_window_gives_its_text_to_an_owner_that_started_again() {
    let machine = machine(
        "restarted",
        r#"
        local path, gau = table.unpack(gauchito.argv)
        local function kill_owner()
            local out = coroutine.yield({ 'run', 'pkill', '-KILL', '-f', gauchito.config .. ' --owner' })
            assert(out.code == 0, tostring(out.code) .. out.stderr)
            repeat until wait('gone').what == 'gone'
        end
        local function disk() return (coroutine.yield({ 'read', path })) end

        remote.gau = gau
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        buf:apply({ gauchito.splice(0, 0, 'A') })
        assert(save_remote(path))
        local typed = buf:apply({ gauchito.splice(0, 0, 'B') })
        sync()

        local first = remote.session
        kill_owner()
        buf:apply({ gauchito.splice(0, 0, 'C') })
        assert(next(assert(resume())) == nil and remote.session ~= first)
        assert(save_remote(path))
        local adopted = disk()

        buf:undo({ typed })
        assert(save_remote(path))
        local undone = disk()

        kill_owner()
        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra cosa\n" > "$0"', path })
        assert(next(assert(resume())) == nil)
        local saved, why = save_remote(path)
        assert(save_remote(path, true))
        local forced = disk()

        kill_owner()
        local mine = remote.links[path]
        remote.links[path] = nil
        assert(connect())
        assert(open_remote(path))
        coroutine.yield({ 'close', remote.owner })
        repeat until wait('gone').what == 'gone'
        remote.links[path] = mine
        mine.buf:apply({ gauchito.splice(0, 0, 'D') })

        local orphans = assert(resume())
        buf = reapply(path, orphans[path])
        assert(save_remote(path))

        local out = { adopted, undone, tostring(saved), why, forced, disk() }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(out, '|') })
        "#,
    );

    assert_eq!(said(machine.window(&[])), "CBAhola\n|CAhola\n|nil|changed on disk|CAhola\n|DCAhola\n");
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}
