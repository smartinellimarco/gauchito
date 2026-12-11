use super::*;

fn config(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs").join(name)).unwrap()
}

fn named(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, Modifiers::NONE)
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), Modifiers::CONTROL)
}

async fn drive(name: &str, keys_sent: Vec<KeyEvent>) -> Option<String> {
    let path = scratch_dir(name).join("notes.txt");

    std::fs::write(&path, "uno dos\n\ttres ñandú\n\nfin").unwrap();

    let (rt, keys) = runtime(vec![path.display().to_string()]);

    for key in keys_sent {
        keys.send(key).unwrap();
    }

    boot(&rt, &config(name)).unwrap();
    settle(&rt).await;
    assert!(rt.done() || rt.error().is_some(), "{name} is still waiting for keys");

    rt.error()
}

#[test]
fn the_helix_config_takes_keys_at_every_edge_of_the_text() {
    let mut keys = Vec::new();

    for c in "ggGgegljjjjkkkkwwwwwwbbbbbbxxxdGoab".chars() {
        keys.push(key(c));
    }

    keys.push(named(KeyCode::Escape));

    for c in "uUGAz".chars() {
        keys.push(key(c));
    }

    keys.push(named(KeyCode::Escape));

    for c in "%dGiy".chars() {
        keys.push(key(c));
    }

    keys.push(named(KeyCode::Backspace));
    keys.push(named(KeyCode::Escape));

    for c in "ggOx".chars() {
        keys.push(key(c));
    }

    keys.push(named(KeyCode::Escape));

    for c in "/o\nnnNvGdp:q!\n".chars() {
        keys.push(if c == '\n' { named(KeyCode::Enter) } else { key(c) });
    }

    run(async { assert_eq!(drive("helix.lua", keys).await, None) })
}

#[test]
fn the_micro_config_takes_keys_at_every_edge_of_the_text() {
    let mut keys = Vec::new();

    for code in
        [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::End, KeyCode::Right, KeyCode::Delete]
    {
        keys.push(named(code));
    }

    for c in "abc".chars() {
        keys.push(key(c));
    }

    for code in
        [KeyCode::Enter, KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Home, KeyCode::Left]
    {
        keys.push(named(code));
    }

    for code in [KeyCode::Backspace, KeyCode::PageDown, KeyCode::PageDown, KeyCode::Backspace, KeyCode::PageUp] {
        keys.push(named(code));
    }

    keys.push(ctrl('z'));
    keys.push(ctrl('a'));
    keys.push(ctrl('x'));
    keys.push(ctrl('v'));
    keys.push(ctrl('q'));
    keys.push(key('n'));

    run(async { assert_eq!(drive("micro.lua", keys).await, None) })
}
