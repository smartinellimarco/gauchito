use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    let recipe = blocks("recipes/owner.md", "```lua,check");

    format!("{top}{recipe}return function()\nif gauchito.argv[1] == '--owner' then return owner() end\n{driver}\nend\n")
}

#[test]
fn a_window_edits_saves_and_reloads_through_an_owner_in_another_process() {
    let dir = std::env::temp_dir().join(format!("gau-owner-{}", std::process::id()));
    let init = dir.join("init.lua");
    let notes = dir.join("notes.txt");
    let driver = r#"
        local gau, init, path = table.unpack(gauchito.argv)
        local said = {}
        local function wait(what)
            local event = coroutine.yield({ 'input', only = 'owner' })
            owner_said(event)
            said[#said + 1] = event.what .. ':' .. tostring(event.err)
            assert(event.what == what, event.what)
        end

        connect(gau, '-c', init, '--owner')
        buf = open_remote(path)
        sel = gauchito.selection(buf)
        file.saved = buf.version
        coroutine.yield(coroutine.create(listen))
        assert(buf:slice(0, buf:len()) == 'hola\n')

        buf:apply({ gauchito.splice(4, 4, ' mundo') })
        sync()
        buf:apply({ gauchito.splice(0, 0, '¡') })
        save_remote()
        wait('saved')
        assert(buf.version == file.saved)
        local first = coroutine.yield({ 'read', path })

        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra cosa\n" > "$0"', path })
        buf:apply({ gauchito.splice(0, 0, 'X') })
        save_remote()
        wait('saved')
        assert(buf.version ~= file.saved)

        put(remote.owner, { kind = 'reload', doc = remote.doc })
        wait('ops')

        local out = table.concat({ first, buf:slice(0, buf:len()), table.concat(said, ' ') }, '|')
        coroutine.yield({ 'send', gauchito.stdio, out })
    "#;

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&init, config(driver)).unwrap();
    std::fs::write(&notes, "hola\n").unwrap();

    let gau = env!("CARGO_BIN_EXE_gau");
    let out = Command::new(gau)
        .arg("-c")
        .arg(&init)
        .args([gau, init.to_str().unwrap(), notes.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "¡hola mundo\n|otra cosa\n|saved:nil saved:changed on disk ops:nil"
    );
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "otra cosa\n");
}
