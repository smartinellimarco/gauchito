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

fn config(driver: &str, history: &str) -> String {
    let tutorial = std::fs::read_to_string(docs().join("tutorial.md")).unwrap();
    let (_, whole) = tutorial.split_once("## The whole file").unwrap();
    let (_, code) = whole.split_once("```lua\n").unwrap();
    let (top, _) = code.split_once("return function()").unwrap();
    let recipe = blocks("recipes/owner.md", "```lua,check")
        .replace("local LINGER = 60000", "local LINGER = 400")
        .replace("local HISTORY = 8", &format!("local HISTORY = {history}"));
    let lsp = blocks("recipes/lsp.md", "```lua,check");

    format!(
        "{top}{recipe}{lsp}return function()
            if gauchito.argv[1] == '--owner' then
                servers.txt = {{ gauchito.exe, '-c', gauchito.config, '--server' }}
                follow.opened, follow.changed, follow.closed = opened, changed, closed
                allowed.hover = hover_at
                notified = diagnose
                return owner()
            end
            if gauchito.argv[1] == '--server' then
                while true do
                    local message = read(gauchito.stdio)
                    if not message then return end
                    local doc = message.params and message.params.textDocument
                    local changes = message.params and message.params.contentChanges
                    local text = doc and doc.text or changes and changes[1].text
                    if message.method == 'textDocument/hover' then
                        local at = message.params.position
                        write(gauchito.stdio, {{ id = message.id, result = {{ contents = at.line .. ':' .. at.character }} }})
                    elseif message.id then
                        write(gauchito.stdio, {{ id = message.id, result = {{}} }})
                    elseif text then
                        local found = {{}}
                        local from, to = text:find('MAL', 1, true)
                        if from then
                            local range = {{ start = {{ line = 0, character = from - 1 }}, ['end'] = {{ line = 0, character = to }} }}
                            found[1] = {{ range = range, message = 'mal', severity = 1 }}
                        end
                        local params = {{ uri = doc.uri, version = doc.version, diagnostics = found }}
                        write(gauchito.stdio, {{ method = 'textDocument/publishDiagnostics', params = params }})
                    end
                end
            end
            if gauchito.argv[1] == '--bridge' then return bridge() end
            local path, role = table.unpack(gauchito.argv)
            local function text() return buf:slice(0, buf:len()) end
            local function disk() return (coroutine.yield({{ 'read', path }})) end
            local function wait(what)
                local event = coroutine.yield({{ 'input', only = 'owner', timeout = 5000 }})
                assert(event, 'the owner never said ' .. what)
                return event
            end
            local function until_said(what)
                repeat until wait(what).what == what
            end
            local function until_has(part)
                while not text():find(part, 1, true) do wait(part) end
            end
            local function kill_owner()
                local out = coroutine.yield({{ 'run', 'pkill', '-KILL', '-f', gauchito.config .. ' --owner' }})
                assert(out.code == 0, 'no owner to kill')
                until_said('gone')
            end
            local function owner_left()
                until_said('gone')
                for _ = 1, 100 do
                    local out = coroutine.yield({{ 'run', 'pgrep', '-f', gauchito.config .. ' --owner' }})
                    if out.code ~= 0 then return end
                    coroutine.yield({{ 'sleep', 50 }})
                end
                error('the owner never left')
            end
            local function again()
                assert(resume())
                buf = remote.links[path].buf
                sel = gauchito.selection(buf)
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
    machine_with(name, driver, "8")
}

fn machine_with(name: &str, driver: &str, history: &str) -> Machine {
    let dir = PathBuf::from(format!("/tmp/gau-{name}-{}", std::process::id()));
    let init = dir.join("init.lua");

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("project")).unwrap();
    std::fs::write(&init, config(driver, history)).unwrap();
    std::fs::write(dir.join("project/notes.txt"), "hola\n").unwrap();

    Machine { dir, init }
}

impl Machine {
    fn window(&self, args: &[&str]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_gau"))
            .arg("-c")
            .arg(&self.init)
            .arg(self.dir.join("project/notes.txt"))
            .args(args)
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn notes(&self) -> String {
        std::fs::read_to_string(self.dir.join("project/notes.txt")).unwrap()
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
fn windows_that_start_at_once_share_one_owner_that_survives_a_lost_line_and_leaves_after_them() {
    let machine = machine(
        "shared",
        r#"
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        buf:apply({ gauchito.splice(0, 0, role) })
        sync()
        for _, other in ipairs({ 'A', 'B', 'C' }) do until_has(other) end
        assert(modified(path))

        if role ~= 'A' then
            until_said('saved')
            assert(not modified(path))
            return
        end

        coroutine.yield({ 'close', remote.owner })
        buf:apply({ gauchito.splice(buf:len(), buf:len(), 'Z') })
        sync()
        until_said('gone')

        again()
        assert(save_remote(path))
        assert(not modified(path))
        coroutine.yield({ 'send', gauchito.stdio, text() })
        "#,
    );
    let windows = [machine.window(&["A"]), machine.window(&["B"]), machine.window(&["C"])];
    let mut said_by = Vec::new();

    for window in windows {
        said_by.push(said(window));
    }

    let text = machine.notes();

    assert_eq!(said_by, [text.clone(), String::new(), String::new()]);
    assert!(text.ends_with("hola\nZ"), "{text}");
    assert_eq!(text.len(), "ABChola\nZ".len());
    assert!(machine.owner_left(), "the owner was still listening after its windows left");
}

#[test]
fn a_window_reaches_the_owner_through_a_bridge_and_asks_for_its_disk() {
    let machine = machine(
        "bridged",
        r#"
        local dir = path:match('^(.*)/')
        local home = dir:match('^(.*)/') .. '/elsewhere'
        coroutine.yield({ 'mkdir', home })
        local place = { 'env', 'HOME=' .. home, 'sh', '-c' }
        local there = home .. '/.cache/gauchito/' .. gauchito.version .. '/init.lua'
        local config = coroutine.yield({ 'read', gauchito.config })
        assert(install(place))
        local installed = coroutine.yield({ 'stat', there })
        assert(install(place))
        assert(coroutine.yield({ 'stat', there }) == installed)
        coroutine.yield({ 'write', there, 'another config', force = true })
        assert(install(place))
        assert(coroutine.yield({ 'read', there }) == config)
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        buf:apply({ gauchito.splice(4, 4, ' mundo') })
        assert(save_remote(path))
        local first = ask({ 'read', path })

        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra cosa\n" > "$0"', path })
        buf:apply({ gauchito.splice(0, 0, 'X') })
        local saved, why = save_remote(path)
        assert(not saved and not reload_remote(path))
        until_has('otra')

        local listed, watch = mirror(dir)
        local stamp = ask({ 'write', dir .. '/new.txt' }, { expected = false }, 'a\255b')
        until_said('changes')
        local bytes, same = ask({ 'read', dir .. '/new.txt' })
        local now = ask({ 'stat', dir .. '/new.txt' })
        local out = ask({ 'run', 'sh', '-c', 'cat' }, { input = 'eco' })
        local again_ = ask({ 'write', dir .. '/new.txt' }, { expected = same }, 'c')
        local late, stale = ask({ 'write', dir .. '/new.txt' }, { expected = same }, 'd')

        local found = {}
        local all = ask({ 'walk', dir }, nil, nil, function(some)
            for _, name in ipairs(some) do found[#found + 1] = name end
        end)
        table.sort(found)

        stop(watch)
        while coroutine.yield({ 'input', only = 'owner', timeout = 300 }) do end
        assert(ask({ 'mkdir', dir .. '/sub' }))
        local quiet = coroutine.yield({ 'input', only = 'owner', timeout = 300 })
        local binary, not_text = ask({ 'run', 'printf', [[\377]] })
        local function sleeping()
            return coroutine.yield({ 'run', 'pgrep', '-f', 'sleep 3[1]' }).code == 0
        end
        local asking = coroutine.yield({ 'start', function() ask({ 'run', 'sleep', '31' }) end })
        repeat coroutine.yield({ 'sleep', 20 }) until sleeping()
        coroutine.yield({ 'cancel', asking })
        sync()
        ask({ 'stat', dir })
        local given_up = not sleeping()
        local refused, no = ask({ 'spawn', 'true' })
        local missing, gone = open_remote(dir)

        local seen = {
            first, text(), why, table.concat(listed, ' '), tostring(#bytes), tostring(stamp == same and same == now),
            out.stdout, table.concat(found, ' '), tostring(all), tostring(quiet), not_text, no, gone,
            tostring(again_ ~= nil and late == nil), stale, tostring(given_up),
        }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(seen, '|') })
        "#,
    );

    assert_eq!(
        said(machine.window(&[])),
        "hola mundo\n|otra cosa\n|changed on disk|notes.txt|3|true|eco|new.txt notes.txt|true|nil|not text|not allowed|is not a file|true|changed on disk|true"
    );
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}

#[test]
fn a_document_outlives_its_owner_with_its_history_and_what_was_never_saved() {
    let machine = machine(
        "kept",
        r#"
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)
        local name = remote.links[path].name
        assert(not modified(path))

        local typed = buf:apply({ gauchito.splice(0, 0, 'A') })
        assert(save_remote(path))
        buf:apply({ gauchito.splice(0, 0, 'B') })
        sync()

        kill_owner()
        buf:apply({ gauchito.splice(0, 0, 'C') })
        again()
        local same = remote.links[path].name == name and modified(path)
        buf:undo({ typed })
        assert(save_remote(path))
        local undone = disk()

        coroutine.yield({ 'close', remote.owner })
        owner_left()
        coroutine.yield({ 'run', 'sh', '-c', 'printf "CBhola\notra\n" > "$0"', path })
        buf:apply({ gauchito.splice(0, 0, 'D') })
        again()
        local merged = remote.links[path].name == name and text()

        buf:apply({ gauchito.splice(0, 0, 'E') })
        sync()
        coroutine.yield({ 'close', remote.owner })
        owner_left()
        remote.links = {}
        assert(connect())
        buf = assert(open_remote(path))
        local unsaved = remote.links[path].name == name and modified(path) and text()

        local seen = { tostring(same), undone, tostring(merged), tostring(unsaved), disk() }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(seen, '|') })
        "#,
    );

    assert_eq!(said(machine.window(&[])), "true|CBhola\n|DCBhola\notra\n|EDCBhola\notra\n|CBhola\notra\n");
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}

#[test]
fn a_window_whose_document_the_owner_no_longer_has_puts_in_what_it_never_saw_saved_and_an_owner_asked_to_quit_keeps_its_documents()
 {
    let machine = machine_with(
        "renamed",
        r#"
        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)
        local first = remote.links[path].name

        kill_owner()
        buf:apply({ gauchito.splice(0, 0, 'A') })
        again()
        local fresh = remote.links[path].name ~= first and modified(path) and text()
        assert(save_remote(path))
        local second = remote.links[path].name

        coroutine.yield({ 'close', remote.owner })
        owner_left()
        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra\n" > "$0"', path })
        again()
        local let_go = remote.links[path].name ~= second and not modified(path) and text()

        local third = remote.links[path].name
        buf:apply({ gauchito.splice(0, 0, 'S') })
        sync()
        ask({ 'stat', path })
        coroutine.yield({ 'run', 'pkill', '-TERM', '-f', gauchito.config .. ' --owner' })
        until_said('gone')
        again()
        local asked = remote.links[path].name == third and modified(path) and text()

        local seen = { tostring(fresh), tostring(let_go), tostring(asked) }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(seen, '|') })
        "#,
        "0",
    );

    assert_eq!(said(machine.window(&[])), "Ahola\n|otra\n|Sotra\n");
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}

#[test]
fn a_file_that_is_not_there_is_the_document_the_window_brings_and_closing_it_lets_it_go() {
    let machine = machine(
        "brought",
        r#"
        local new = path .. '.new'
        assert(connect())
        buf = assert(open_remote(path))

        local mine = assert(new_remote(new, 'nuevo\n'))
        local brought = remote.links[new].name:find('^window/') ~= nil and not modified(new)
        mine:apply({ gauchito.splice(0, 0, 'A') })
        assert(modified(new) and save_remote(new))
        local written = ask({ 'read', new })

        close_remote(path)
        local there = assert(new_remote(path, 'x\n'))
        local theirs = remote.links[path].name:find('^window/') == nil and not modified(path)
        local had = there:slice(0, there:len())

        mine:apply({ gauchito.splice(0, 0, 'B') })
        sync()
        close_remote(new)
        ask({ 'stat', new })
        kill_owner()
        again()
        mine = assert(open_remote(new))
        local kept = modified(new) and mine:slice(0, mine:len())

        local seen = { tostring(brought), written, tostring(theirs), had, tostring(kept) }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(seen, '|') })
        "#,
    );

    assert_eq!(said(machine.window(&[])), "true|Anuevo\n|true|hola\n|BAnuevo\n");
    assert!(machine.owner_left(), "the owner was still listening after its window left");
}

#[test]
fn a_window_whose_owner_cannot_listen_says_why() {
    let machine = machine("long", "coroutine.yield({ 'send', gauchito.stdio, select(2, connect()) })");
    let state = machine.dir.join("x".repeat(120));
    let window = Command::new(env!("CARGO_BIN_EXE_gau"))
        .arg("-c")
        .arg(&machine.init)
        .env("XDG_STATE_HOME", &state)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    assert!(said(window).starts_with("too long: "));
}

#[test]
fn a_language_server_at_the_owner_marks_every_window_s_text_and_answers_about_a_place() {
    let machine = machine(
        "served",
        r#"
        local function marked()
            local found = {}
            for i, note in ipairs(notes(path, 'diagnostics')) do
                found[i] = text():sub(note.from + 1, note.to) .. '@' .. note.from .. ':' .. note.note.message
            end
            return table.concat(found, ' ')
        end

        assert(connect())
        buf = assert(open_remote(path))
        sel = gauchito.selection(buf)

        if role == 'late' then
            while marked() == '' do wait('notes') end
            local came = marked()
            buf:apply({ gauchito.splice(buf:len(), buf:len(), 'Y') })
            sync()
            coroutine.yield({ 'send', gauchito.stdio, came })
            return
        end

        buf:apply({ gauchito.splice(4, 4, ' MAL') })
        sync()
        while marked() == '' do wait('notes') end
        local found = marked()

        buf:apply({ gauchito.splice(0, 0, '>> ') })
        local moved = marked()
        local said = ask({ 'hover', path, buf:pin(11, 'left') })
        local none, why = ask({ 'hover', path .. 'x', buf:pin(0, 'left') })

        until_has('Y')
        local seen = { found, moved, said, tostring(none), why }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(seen, '|') })
        "#,
    );
    let first = machine.window(&["first"]);

    std::thread::sleep(Duration::from_millis(600));

    let late = machine.window(&["late"]);

    assert_eq!(said(late), "MAL@5:mal");
    assert_eq!(said(first), "MAL@5:mal|MAL@8:mal|0:8|nil|no server");
    assert!(machine.owner_left(), "the owner was still listening after its windows left");
}
