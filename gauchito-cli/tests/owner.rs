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
        local dir = path:match('^(.*)/')

        connect(gau, '-c', init, '--owner')
        local doc
        buf, doc = open_remote(path)
        sel = gauchito.selection(buf)
        assert(buf:slice(0, buf:len()) == 'hola\n')

        buf:apply({ gauchito.splice(4, 4, ' mundo') })
        sync()
        buf:apply({ gauchito.splice(0, 0, '¡') })
        assert(save_remote(doc) == buf.version)
        local first = coroutine.yield({ 'read', path })

        coroutine.yield({ 'run', 'sh', '-c', 'printf "otra cosa\n" > "$0"', path })
        buf:apply({ gauchito.splice(0, 0, 'X') })
        local saved, why = save_remote(doc)
        assert(not saved)

        assert(not reload_remote(doc))
        assert(coroutine.yield({ 'input', only = 'owner' }).doc == doc)

        local listed = ask({ 'walk', dir })
        local renamed = ask({ 'rename', dir .. '/init.lua', dir .. '/moved.lua' })
        local refused, no = ask({ 'run', 'true' })
        local missing, gone = open_remote(dir)

        local out = { first, buf:slice(0, buf:len()), why, table.concat(listed, ' '), tostring(renamed), no, gone }
        coroutine.yield({ 'send', gauchito.stdio, table.concat(out, '|') })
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
        "¡hola mundo\n|otra cosa\n|changed on disk|init.lua notes.txt|true|not allowed|is not a file"
    );
    assert!(dir.join("moved.lua").exists());
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "otra cosa\n");
}
