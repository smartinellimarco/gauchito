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
    drive_file(&scratch_dir(name).join("notes.txt"), name, keys_sent.into_iter().map(Input::Key).collect()).await
}

async fn drive_file(path: &Path, name: &str, sent: Vec<Input>) -> Option<String> {
    std::fs::write(path, "uno dos\n\ttres ñandú\n\nfin").unwrap();

    let (rt, keys) = runtime(vec![path.display().to_string()]);

    for input in sent {
        keys.0.send(input).unwrap();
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

fn typed(text: &str) -> Vec<Input> {
    let mut keys = Vec::new();

    for c in text.chars() {
        keys.push(Input::Key(match c {
            '\n' => named(KeyCode::Enter),
            '\u{1b}' => named(KeyCode::Escape),
            c => key(c),
        }));
    }

    keys
}

#[test]
fn the_helix_config_jumps_through_its_history_by_a_time_span() {
    let path = scratch_dir("helix-earlier").join("notes.txt");
    let back = "ia\u{1b}ib\u{1b}:earlier 1s\n:w\n:q\n";
    let forth = "ia\u{1b}ib\u{1b}:earlier 1 min\n:later 1h 1s\n:earlier 1x\n:earlier 1s 2s\n:w\n:q\n";

    run(async {
        assert_eq!(drive_file(&path, "helix.lua", typed(back)).await, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "uno dos\n\ttres ñandú\n\nfin");

        assert_eq!(drive_file(&path, "helix.lua", typed(forth)).await, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abuno dos\n\ttres ñandú\n\nfin");
    })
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

fn clicks(count: usize, then: char) -> Vec<Input> {
    let click =
        MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: 6, row: 0, modifiers: Modifiers::NONE };
    let mut sent = vec![Input::Mouse(click); count];

    sent.extend([key(then), ctrl('s'), ctrl('q')].map(Input::Key));

    sent
}

#[test]
fn the_micro_config_selects_the_word_on_a_second_click_and_the_line_on_a_third() {
    let path = scratch_dir("micro-clicks").join("notes.txt");

    run(async {
        assert_eq!(drive_file(&path, "micro.lua", clicks(1, 'X')).await, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "uno Xdos\n\ttres ñandú\n\nfin\n");

        assert_eq!(drive_file(&path, "micro.lua", clicks(2, 'X')).await, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "uno X\n\ttres ñandú\n\nfin\n");

        assert_eq!(drive_file(&path, "micro.lua", clicks(3, 'X')).await, None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "X\ttres ñandú\n\nfin\n");
    })
}
