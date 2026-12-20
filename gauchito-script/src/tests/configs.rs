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

    drive_files(&[path], name, sent).await
}

async fn drive_files(paths: &[&Path], name: &str, sent: Vec<Input>) -> Option<String> {
    let (rt, keys) = runtime(paths.iter().map(|path| path.display().to_string()).collect());

    for input in sent {
        keys.0.send(input).unwrap();
    }

    boot(&rt, &config(name)).unwrap();
    settle(&rt).await;
    assert!(rt.done() || rt.error().is_some(), "{name} is still waiting for keys");

    rt.error()
}

// What a file that held `text` holds after the config `name` took `sent`.
async fn edited(name: &str, text: &str, sent: Vec<Input>) -> String {
    let path = scratch_dir("edited").join("notes.txt");

    std::fs::write(&path, text).unwrap();
    assert_eq!(drive_files(&[&path], name, sent).await, None);

    std::fs::read_to_string(&path).unwrap()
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

fn keys_of(events: &[KeyEvent]) -> Vec<Input> {
    events.iter().copied().map(Input::Key).collect()
}

fn alt(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), Modifiers::ALT)
}

fn shift(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, Modifiers::SHIFT)
}

fn press(column: u16, row: u16, modifiers: Modifiers) -> Input {
    Input::Mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column, row, modifiers })
}

#[test]
fn the_micro_config_types_at_each_of_two_selections_that_touch() {
    let sent = keys_of(&[shift(KeyCode::Right), alt('n'), key('b'), key('c'), ctrl('s'), ctrl('q')]);

    run(async { assert_eq!(edited("micro.lua", "aa\n", sent).await, "bcbc\n") })
}

#[test]
fn the_micro_config_asks_before_closing_a_text_that_took_the_place_of_the_saved_one() {
    let sent = keys_of(&[key('a'), ctrl('s'), ctrl('z'), key('b'), named(KeyCode::Left), ctrl('q'), key('y')]);

    run(async { assert_eq!(edited("micro.lua", "x\n", sent).await, "bx\n") })
}

#[test]
fn the_micro_config_breaks_lines_as_the_file_does() {
    let mut sent = keys_of(&[named(KeyCode::Right), named(KeyCode::Enter)]);

    sent.push(Input::Paste("x\ny".into()));
    sent.extend(keys_of(&[ctrl('s'), ctrl('q')]));

    run(async { assert_eq!(edited("micro.lua", "ab\r\nc\r\n", sent).await, "a\r\nx\r\nyb\r\nc\r\n") })
}

#[test]
fn the_micro_config_takes_an_empty_paste_as_no_change() {
    let mut sent = vec![Input::Paste(String::new())];

    sent.extend(keys_of(&[ctrl('q')]));

    run(async { assert_eq!(edited("micro.lua", "x\n", sent).await, "x\n") })
}

#[test]
fn the_micro_config_keeps_the_column_of_up_and_down_for_each_tab() {
    let dir = scratch_dir("micro-tabs");
    let (first, second) = (dir.join("a"), dir.join("b"));
    let tab = first.display().to_string().len() as u16 + 4;

    std::fs::write(&first, "abcdef\nabcdef\n").unwrap();
    std::fs::write(&second, "abcdef\nabcdef\n").unwrap();

    let mut sent = keys_of(&[named(KeyCode::End), named(KeyCode::Down)]);

    sent.push(press(tab, 0, Modifiers::NONE));
    sent.extend(keys_of(&[named(KeyCode::Down), key('X'), ctrl('s'), ctrl('q'), ctrl('q')]));

    run(async {
        assert_eq!(drive_files(&[&first, &second], "micro.lua", sent).await, None);
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "abcdef\nXabcdef\n");
    })
}

#[test]
fn the_micro_config_removes_the_cursor_added_last() {
    let mut sent = vec![press(4, 0, Modifiers::NONE), press(7, 0, Modifiers::CONTROL), press(2, 0, Modifiers::CONTROL)];

    sent.extend(keys_of(&[alt('p'), key('X'), alt('p'), key('Y'), ctrl('s'), ctrl('q')]));

    run(async { assert_eq!(edited("micro.lua", "abcdef\n", sent).await, "abXYcdeXf\n") })
}

#[test]
fn the_micro_config_asks_before_opening_over_unsaved_changes() {
    let dir = scratch_dir("micro-open");
    let (first, second) = (dir.join("a"), dir.join("b"));

    for (answer, kept) in [('y', "xone\n"), ('n', "one\n")] {
        std::fs::write(&first, "one\n").unwrap();
        std::fs::write(&second, "two\n").unwrap();

        let mut sent = keys_of(&[key('x'), ctrl('o')]);

        sent.extend(typed(&format!("{}\n{answer}z", second.display())));
        sent.extend(keys_of(&[ctrl('s'), ctrl('q')]));

        run(async {
            assert_eq!(drive_files(&[&first], "micro.lua", sent).await, None);
            assert_eq!(std::fs::read_to_string(&first).unwrap(), kept);
            assert_eq!(std::fs::read_to_string(&second).unwrap(), "ztwo\n");
        });
    }
}

#[test]
fn the_micro_config_edits_its_command_bar_by_whole_graphemes() {
    let mut sent = keys_of(&[ctrl('e')]);

    sent.extend(typed("replaceall one e\u{301}"));
    sent.extend(keys_of(&[named(KeyCode::Backspace)]));
    sent.extend(typed("z\n"));
    sent.extend(keys_of(&[ctrl('s'), ctrl('q')]));

    run(async { assert_eq!(edited("micro.lua", "one\n", sent).await, "z\n") })
}

// helix.lua with its own folder `dir`, as `gau` started there, through `:cd`.
fn at(dir: &Path, then: &str) -> Vec<Input> {
    typed(&format!(":cd {}\n{then}", dir.display()))
}

#[test]
fn the_helix_config_opens_what_a_search_finds_in_the_folder_it_moved_to() {
    let dir = scratch_dir("helix-cd");
    let (start, found) = (dir.join("start.txt"), dir.join("found.txt"));

    std::fs::write(&start, "one\n").unwrap();
    std::fs::write(&found, "needle\n").unwrap();

    for open in [" /needle\n", ":o found.txt\n", " ffound\n"] {
        std::fs::write(&found, "needle\n").unwrap();

        run(async {
            assert_eq!(drive_files(&[&start], "helix.lua", at(&dir, &format!("{open}ix\u{1b}:w\n:q!\n"))).await, None);
            assert_eq!(std::fs::read_to_string(&found).unwrap(), "xneedle\n", "{open}");
        });
    }
}

#[test]
fn the_helix_config_has_one_document_for_every_way_to_write_a_path() {
    let dir = scratch_dir("helix-names");
    let file = dir.join("a.txt");

    std::fs::write(&file, "\n").unwrap();

    let keys = ":o a.txt\nix\u{1b}:o ./a.txt\niy\u{1b}:o ../".to_string()
        + dir.file_name().unwrap().to_str().unwrap()
        + "/a.txt\niz\u{1b}:w\n:q\n";

    run(async {
        assert_eq!(drive_files(&[], "helix.lua", at(&dir, &keys)).await, None);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "xyz\n");
    })
}

#[test]
fn the_helix_config_has_one_document_for_a_link_and_the_file_it_reaches() {
    let dir = scratch_dir("helix-link");
    let file = dir.join("a.txt");

    std::fs::write(&file, "\n").unwrap();
    std::os::unix::fs::symlink("a.txt", dir.join("link.txt")).unwrap();

    run(async {
        assert_eq!(
            drive_files(&[], "helix.lua", at(&dir, ":o a.txt\nix\u{1b}:o link.txt\niy\u{1b}:w\n:q\n")).await,
            None
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "xy\n");
    })
}

#[test]
fn the_helix_config_searches_back_only_before_the_selection_as_helix_does() {
    run(async { assert_eq!(edited("helix.lua", "aaa\n", typed("l?aa\niZ\u{1b}:w\n:q\n")).await, "aZaa\n") })
}

#[test]
fn the_helix_config_opens_a_changed_file_from_a_folder_inside_the_repository() {
    let dir = scratch_dir("helix-changed");
    let inside = dir.join("inside");
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");

        git.current_dir(&dir).args(["-c", "user.name=test", "-c", "user.email=test@localhost"]).args(args);
        assert!(git.output().unwrap().status.success());
    };

    std::fs::create_dir(&inside).unwrap();
    std::fs::write(dir.join("old name.txt"), "one\n").unwrap();
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-qm", "one"]);
    git(&["mv", "old name.txt", "new name.txt"]);

    run(async {
        assert_eq!(drive_files(&[], "helix.lua", at(&inside, " g\nix\u{1b}:w\n:q!\n")).await, None);
        assert_eq!(std::fs::read_to_string(dir.join("new name.txt")).unwrap(), "xone\n");
    })
}

#[test]
fn the_helix_config_goes_on_with_a_macro_after_its_shell_command() {
    let keys = "Q:insert-output printf x\niy\u{1b}Qq:w\n:q\n";

    run(async { assert_eq!(edited("helix.lua", "\n", typed(keys)).await, "yyxx\n") })
}

#[test]
fn the_helix_config_keeps_each_column_when_two_cursors_become_one() {
    // A cursor on each x. Up, the first two meet; down, the third goes back to its own column.
    let keys = "%sx\nkjiy\u{1b}:w\n:q\n";

    run(async { assert_eq!(edited("helix.lua", "x\nx\nabcdx\n", typed(keys)).await, "x\nyx\nabcdyx\n") })
}

#[test]
fn the_micro_config_duplicates_lines_after_their_selections_were_deleted() {
    let sent = keys_of(&[
        shift(KeyCode::Right),
        alt('n'),
        named(KeyCode::Backspace),
        ctrl('d'),
        key('Z'),
        ctrl('s'),
        ctrl('q'),
    ]);

    run(async { assert_eq!(edited("micro.lua", "xa\nxb\n", sent).await, "Za\na\nZb\nb\n") })
}

#[test]
fn the_helix_config_replaces_and_deletes_a_pair_of_many_bytes() {
    run(async {
        assert_eq!(edited("helix.lua", "«a»\n", typed("lmr«(:w\n:q\n")).await, "(a)\n");
        assert_eq!(edited("helix.lua", "«a»\n", typed("lmd«:w\n:q\n")).await, "a\n");
    })
}
