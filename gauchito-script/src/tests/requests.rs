use super::*;

#[test]
fn an_unknown_request_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'slep', 10 }) end").unwrap();
        assert!(rt.error().unwrap().contains("unknown request"));
    })
}

#[test]
fn keys_sent_before_anyone_asks_are_kept_in_order() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        for c in "abc".chars() {
            keys.send(key(c)).unwrap();
        }
        boot(&rt, EDITOR).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return buf:slice(0, buf:len())"), "abc");
    })
}

#[test]
fn asking_past_the_last_key_is_an_error() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        keys.send(key('a')).unwrap();
        drop(keys);
        boot(&rt, EDITOR).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error().unwrap(), "no input left");
    })
}

#[test]
fn only_leaves_the_other_kinds_queued_in_order() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                seen = {}
                return function()
                    coroutine.yield({ 'post', { kind = 'first' } })
                    coroutine.yield({ 'post', { kind = 'second' } })
                    local key = coroutine.yield({ 'input', only = 'key' })
                    table.insert(seen, key.ch)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                    table.insert(seen, coroutine.yield({ 'input' }).kind)
                end
                "#,
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "a first second");
    })
}

#[test]
fn a_timeout_answers_nil_and_an_event_in_time_stops_it() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    timed_out = coroutine.yield({ 'input', timeout = 5 }) == nil
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'post', { kind = 'key', ch = 'a' } })
                    end))
                    got = coroutine.yield({ 'input', timeout = 5000 }).ch
                end
                "#,
        )
        .unwrap();
        let started = tokio::time::Instant::now();
        settle(&rt).await;
        assert!(eval::<bool>(&rt, "return timed_out"));
        assert_eq!(eval::<String>(&rt, "return got"), "a");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(rt.done());
    })
}

#[test]
fn a_second_reader_is_an_error_of_that_coroutine() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        coroutine.yield({ 'input' })
                        reached = true
                    end))
                    failure = coroutine.yield({ 'input', only = 'error' }).message
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return reached == nil"));
        assert!(eval::<String>(&rt, "return failure").contains("another coroutine"));
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn a_key_carries_its_code_char_and_modifiers() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        let config = r#"
            seen = {}
            return function()
                while #seen < 4 do
                    local k = coroutine.yield({ 'input' })
                    local flags = (k.shift and 'S' or '') .. (k.alt and 'A' or '') .. (k.ctrl and 'C' or '')
                    seen[#seen + 1] = k.code .. ':' .. (k.ch or '') .. ':' .. flags
                end
            end
        "#;
        boot(&rt, config).unwrap();
        for key in [
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT | KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE),
        ] {
            keys.send(key).unwrap();
        }
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, ' ')"), "char:x:AC char:A:S tab::S f5::");
    })
}

#[test]
fn a_mouse_event_says_what_happened_and_where() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "seen = {}
             return function()
                 gauchito.mouse(true)
                 for _ = 1, 2 do
                     local m = coroutine.yield({ 'input', only = 'mouse' })
                     seen[#seen + 1] = table.concat({ m.action, tostring(m.button), tostring(m.direction),
                         m.x, m.y, tostring(m.ctrl) }, ' ')
                 end
             end",
        )
        .unwrap();
        for (kind, modifiers) in [
            (MouseEventKind::Down(MouseButton::Left), KeyModifiers::CONTROL),
            (MouseEventKind::ScrollUp, KeyModifiers::NONE),
        ] {
            let mouse = MouseEvent { kind, column: 4, row: 2, modifiers };
            keys.0.send(Input::Mouse(mouse)).unwrap();
        }
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(
            eval::<String>(&rt, "return table.concat(seen, '|')"),
            "press left nil 4 2 true|scroll nil up 4 2 false"
        );
    })
}

#[test]
fn a_resize_arrives_as_an_event_with_the_new_size() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            "return function()
                 local ev = coroutine.yield({ 'input', only = 'resize' })
                 seen = ev.kind .. ' ' .. ev.w .. 'x' .. ev.h
             end",
        )
        .unwrap();
        keys.0.send(Input::Resize(100, 30)).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "resize 100x30");
    })
}

#[test]
fn a_signal_reaches_the_reader_as_an_event() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(&rt, "return function() name = coroutine.yield({ 'input', only = 'signal' }).name end").unwrap();
        keys.0.send(Input::Signal("term")).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return name"), "term");
    })
}

#[test]
fn suspend_hands_the_screen_over_and_goes_on_after() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let drawn = boot_drawing(&rt, "return function() coroutine.yield({ 'suspend' }) seen = 'back' end");
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(drawn.borrow()[0].symbols, "suspended");
        assert_eq!(eval::<String>(&rt, "return seen"), "back");
    })
}

#[test]
fn read_of_a_missing_file_says_missing() {
    run(async {
        let dir = scratch_dir("read-missing");
        let (rt, _keys) = runtime(vec![dir.join("none").display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local bytes, err = coroutine.yield({ 'read', gauchito.argv[1] })
                    seen = tostring(bytes) .. '|' .. err
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|missing");
    })
}

#[test]
fn read_that_fails_resumes_with_nil_and_a_message() {
    run(async {
        let dir = scratch_dir("read-fails");
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local bytes, err = coroutine.yield({ 'read', gauchito.argv[1] })
                    seen = tostring(bytes) .. '|' .. err
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|is not a file");
    })
}

#[test]
fn write_and_read_carry_the_bytes_as_they_are() {
    run(async {
        let dir = scratch_dir("write-read");
        let path = dir.join("history.bin");
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield({ 'write', gauchito.argv[1], 'a\0\255b', expected = false })
                    local bytes = coroutine.yield({ 'read', gauchito.argv[1] })
                    seen = tostring(bytes == 'a\0\255b')
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
        assert_eq!(std::fs::read(&path).unwrap(), [b'a', 0, 255, b'b']);
    })
}

#[test]
fn a_file_read_into_a_buffer_keeps_every_byte() {
    run(async {
        let dir = scratch_dir("read-buffer");
        let path = dir.join("notes.txt");
        std::fs::write(&path, "\u{feff}uno\r\ndos").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local bytes, stamp = coroutine.yield({ 'read', gauchito.argv[1] })
                    local buf = gauchito.buf.new(bytes)
                    seen = { buf:slice(0, buf:len()), buf:line_ending(),
                             tostring(buf:ends_with_newline()), tostring(stamp == stamp) }
                    indent = buf:indent()
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return table.concat(seen, '|')"), "\u{feff}uno\r\ndos|crlf|false|true");
        assert!(eval::<bool>(&rt, "return indent == nil"));
    })
}

#[test]
fn a_buffer_goes_to_disk_and_comes_back_without_crossing_into_lua() {
    run(async {
        let dir = scratch_dir("buffer-text");
        std::fs::write(dir.join("latin1.txt"), b"a\xf1o").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        let source = "return function()
            local dir = gauchito.argv[1]
            local buf = gauchito.buf.new(string.rep('año ', 5000))
            local stamp = coroutine.yield({ 'write', dir .. '/a.txt', buf, expected = false })
            coroutine.yield({ 'write', dir .. '/b.txt', { buf, 5, 10 }, expected = false })
            local back, again = coroutine.yield({ 'read', dir .. '/a.txt', buffer = true })
            local part = coroutine.yield({ 'read', dir .. '/b.txt', buffer = true })
            local none, err = coroutine.yield({ 'read', dir .. '/latin1.txt', buffer = true })
            local other = gauchito.buf.new('x')
            other:replace(part)
            seen = tostring(back:len() == buf:len() and again == stamp) .. ' '
                .. part:slice(0, part:len()) .. ' ' .. other:slice(0, other:len()) .. ' '
                .. tostring(none) .. ' ' .. err
        end";
        boot(&rt, source).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true año  año  nil not utf-8");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "año ".repeat(5000));
    })
}

#[test]
fn a_write_that_expects_no_file_creates_it_and_hands_back_its_stamp() {
    run(async {
        let dir = scratch_dir("write-new");
        let path = dir.join("new.txt");
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local written = coroutine.yield({ 'write', path, 'hola\n', expected = false })
                    local _, stamp = coroutine.yield({ 'read', path })
                    local _, err = coroutine.yield({ 'write', path, 'again\n', expected = false })
                    seen = tostring(written == stamp) .. '|' .. err
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true|changed on disk");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hola\n");
    })
}

#[test]
fn a_write_over_a_file_changed_since_it_was_read_needs_force() {
    run(async {
        let dir = scratch_dir("write-conflict");
        let path = dir.join("shared.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local _, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield({ 'input' })
                    local ok, err = coroutine.yield({ 'write', path, 'mine\n', expected = stamp })
                    local forced = coroutine.yield({ 'write', path, 'mine\n', force = true })
                    seen = tostring(ok) .. '|' .. err .. '|' .. tostring(forced ~= false)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "theirs, and longer\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|changed on disk|true");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine\n");
    })
}

#[test]
fn a_write_that_expects_nothing_and_a_change_since_nothing_are_errors() {
    for (request, message) in [
        ("{ 'write', 'f.txt', 'x' }", "write: needs expected, or force = true"),
        ("{ 'write', 'f.txt', 'x', expected = 1 }", "write: expected must be a stamp or false"),
        ("{ 'changed', 'f.txt' }", "changed: since must be a stamp or false"),
    ] {
        run(async {
            let (rt, _keys) = runtime(vec![]);
            boot(&rt, &format!("return function() coroutine.yield({request}) end")).unwrap();
            settle(&rt).await;
            let error = rt.error().unwrap();
            assert!(error.contains(message), "{error}");
        })
    }
}

#[test]
fn write_into_a_missing_folder_needs_parents() {
    run(async {
        let dir = scratch_dir("write-parents");
        let path = dir.join("state").join("gau").join("history.bin");
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local _, err = coroutine.yield({ 'write', path, 'x', expected = false })
                    local ok = coroutine.yield({ 'write', path, 'x', expected = false, parents = true })
                    seen = err .. '|' .. tostring(ok ~= nil)
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "no folder|true");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
    })
}

#[test]
fn a_write_still_writing_when_the_config_returns_is_waited_for() {
    run(async {
        let dir = scratch_dir("write-at-exit");
        let path = dir.join("late.txt");
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'write', gauchito.argv[1], 'written\n', expected = false })
                    end))
                    -- One turn, so the write starts before this returns.
                    coroutine.yield({ 'sleep', 0 })
                end
                "#,
        )
        .unwrap();
        // Like the cli loop: stop as soon as the config is done, not once everything settles.
        while !rt.done() {
            rt.run_ready();
            if !rt.done() {
                rt.woken().await;
            }
        }
        rt.writes_done().await;
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "written\n");
    })
}

#[test]
fn writes_and_reads_asked_at_once_never_see_each_other_halfway() {
    run(async {
        let dir = scratch_dir("at-once");
        let path = dir.join("twice.txt");
        let first = "first\n".repeat(100_000);
        let second = "second\n".repeat(100_000);
        let (rt, _keys) = runtime(vec![path.display().to_string(), first.clone(), second.clone()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    coroutine.yield(coroutine.create(function()
                        first = coroutine.yield({ 'write', path, gauchito.argv[2], force = true })
                    end))
                    coroutine.yield(coroutine.create(function()
                        second = coroutine.yield({ 'write', path, gauchito.argv[3], force = true })
                    end))
                    coroutine.yield(coroutine.create(function()
                        local bytes, err = coroutine.yield({ 'read', path })
                        read = bytes or err
                    end))
                    while not (first and second and read) do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        let read = eval::<String>(&rt, "return read");
        assert!([first.as_str(), second.as_str(), "missing"].contains(&read.as_str()), "read {} bytes", read.len());
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk == first || on_disk == second, "{} bytes on disk", on_disk.len());
    })
}

#[test]
fn a_read_during_a_write_sees_the_file_whole_before_or_after() {
    run(async {
        let dir = scratch_dir("read-during-write");
        let path = dir.join("big.txt");
        let text = "a line of text\n".repeat(300_000);
        std::fs::write(&path, &text).unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local bytes, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        read = coroutine.yield({ 'read', path })
                    end))
                    coroutine.yield({ 'write', path, 'x' .. bytes, expected = stamp })
                    while not read do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        let read = eval::<String>(&rt, "return read");
        assert!(read == text || read == format!("x{text}"), "read {} bytes", read.len());
    })
}

#[test]
fn stat_answers_the_stamp_now_or_false_without_waiting() {
    run(async {
        let dir = scratch_dir("stat");
        let path = dir.join("here.txt");
        std::fs::write(&path, "here\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string(), dir.join("gone.txt").display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local _, stamp = coroutine.yield({ 'read', gauchito.argv[1] })
                    same = coroutine.yield({ 'stat', gauchito.argv[1] }) == stamp
                    gone = coroutine.yield({ 'stat', gauchito.argv[2] })
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return same"));
        assert!(eval::<bool>(&rt, "return gone == false"));
    })
}

#[test]
fn stat_never_sees_a_write_halfway() {
    run(async {
        let dir = scratch_dir("stat-during-write");
        let path = dir.join("big.txt");
        std::fs::write(&path, "a line of text\n".repeat(300_000)).unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local bytes, stamp = coroutine.yield({ 'read', path })
                    before = stamp
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        seen = coroutine.yield({ 'stat', path })
                    end))
                    written = coroutine.yield({ 'write', path, 'x' .. bytes, expected = stamp })
                    while seen == nil do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return seen == written or seen == before"));
    })
}

#[test]
fn editorconfig_answers_the_properties_for_a_path() {
    run(async {
        let dir = scratch_dir("editorconfig");
        std::fs::write(
            dir.join(".editorconfig"),
            "root = true\n[*.txt]\nend_of_line = CRLF\nindent_style = tab\n[*.md]\ntab_width = 8\n",
        )
        .unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local ec = coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/notes.txt' })
                    txt = ec.end_of_line .. '|' .. ec.indent_style .. '|' .. ec.indent_size .. '|' .. tostring(ec.tab_width)
                    other = next(coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/a.rs' })) == nil
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return txt"), "crlf|tab|tab|nil");
        assert!(eval::<bool>(&rt, "return other"));
    })
}

#[test]
fn a_broken_editorconfig_answers_nil_and_a_message() {
    run(async {
        let dir = scratch_dir("editorconfig-broken");
        std::fs::write(dir.join(".editorconfig"), "root = true\n[*.txt]\n= value\n").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local ec, err = coroutine.yield({ 'editorconfig', gauchito.argv[1] .. '/notes.txt' })
                    seen = tostring(ec) .. '|' .. tostring(err ~= nil)
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "nil|true");
    })
}

const WATCH: &str = r#"
        return function()
            local path = gauchito.argv[1]
            local _, stamp = coroutine.yield({ 'read', path })
            coroutine.yield({ 'input' })
            local now = coroutine.yield({ 'changed', path, since = stamp })
            seen = now == false and 'removed' or 'modified'
        end
    "#;

#[test]
fn changed_answers_once_the_file_is_written() {
    run(async {
        let dir = scratch_dir("changed");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert!(!rt.done());

        std::fs::write(&path, "after, and longer\n").unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "modified");
    })
}

#[test]
fn changed_answers_false_once_the_file_is_gone() {
    run(async {
        let dir = scratch_dir("removed");
        let path = dir.join("doomed.txt");
        std::fs::write(&path, "bye\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        keys.send(key('x')).unwrap();
        settle(&rt).await;

        std::fs::remove_file(&path).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "removed");
    })
}

#[test]
fn changed_answers_right_away_for_a_file_already_changed() {
    run(async {
        let dir = scratch_dir("changed-before");
        let path = dir.join("early.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(&rt, WATCH).unwrap();
        settle(&rt).await;
        std::fs::write(&path, "changed before anyone watched\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "modified");
    })
}

#[test]
fn asking_since_the_last_answer_waits_for_the_next_change() {
    run(async {
        let dir = scratch_dir("once");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                count = 0
                return function()
                    local path = gauchito.argv[1]
                    local _, since = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        while true do
                            since = coroutine.yield({ 'changed', path, since = since })
                            count = count + 1
                        end
                    end))
                    coroutine.yield({ 'input' })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;

        std::fs::write(&path, "after\n!").unwrap();
        for _ in 0..50 {
            settle(&rt).await;
            if eval::<i64>(&rt, "return count") == 1 {
                break;
            }
        }
        settle(&rt).await;
        assert_eq!(eval::<i64>(&rt, "return count"), 1);

        std::fs::write(&path, "and again, longer\n").unwrap();
        for _ in 0..50 {
            settle(&rt).await;
            if eval::<i64>(&rt, "return count") == 2 {
                break;
            }
        }
        assert_eq!(eval::<i64>(&rt, "return count"), 2);
        assert_eq!(rt.error(), None);
    })
}

#[test]
fn a_write_right_after_its_own_is_reported() {
    run(async {
        let dir = scratch_dir("after-write");
        let path = dir.join("mine.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local written = coroutine.yield({ 'write', path, 'still mine\n', force = true })
                    coroutine.yield({ 'input' })
                    local now = coroutine.yield({ 'changed', path, since = written })
                    seen = tostring(now ~= written)
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "theirs, written after\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
    })
}

#[test]
fn changed_never_sees_a_write_halfway() {
    run(async {
        let dir = scratch_dir("ask-during-write");
        let path = dir.join("big.txt");
        std::fs::write(&path, "a line of text\n".repeat(300_000)).unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local bytes, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        coroutine.yield({ 'sleep', 1 })
                        seen = coroutine.yield({ 'changed', path, since = stamp })
                    end))
                    written = coroutine.yield({ 'write', path, 'x' .. bytes, expected = stamp })
                    while seen == nil do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<bool>(&rt, "return seen == written"));
    })
}

#[test]
fn a_write_answers_before_a_watcher_hears_of_it() {
    run(async {
        let dir = scratch_dir("answer-first");
        let path = dir.join("mine.txt");
        std::fs::write(&path, "mine\n").unwrap();
        let (rt, _keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    _, stamp = coroutine.yield({ 'read', path })
                    coroutine.yield(coroutine.create(function()
                        local now = coroutine.yield({ 'changed', path, since = stamp })
                        seen = tostring(now == stamp)
                    end))
                    stamp = coroutine.yield({ 'write', path, 'still mine\n', expected = stamp })
                    while not seen do coroutine.yield({ 'sleep', 10 }) end
                end
                "#,
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true");
    })
}

#[test]
fn cancelling_a_wait_on_changed_stops_watching_its_folder() {
    run(async {
        let dir = scratch_dir("cancel-changed");
        let path = dir.join("watched.txt");
        std::fs::write(&path, "before\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local _, stamp = coroutine.yield({ 'read', path })
                    local watcher = coroutine.create(function()
                        coroutine.yield({ 'changed', path, since = stamp })
                    end)
                    coroutine.yield(watcher)
                    coroutine.yield({ 'input' })
                    coroutine.yield({ 'cancel', watcher })
                    coroutine.yield({ 'input' })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.host.files.watcher.borrow().as_ref().map(|watcher| watcher.watching()), Some(1));

        keys.send(key('x')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.host.files.watcher.borrow().as_ref().map(|watcher| watcher.watching()), Some(0));
    })
}

fn ran(lua_request: &str) -> String {
    run(async {
        let (rt, _keys) = runtime(vec![std::env::temp_dir().display().to_string()]);
        boot(
            &rt,
            &format!(
                "return function() local r, err = coroutine.yield({lua_request}) \
                 seen = r and (tostring(r.code) .. '|' .. r.stdout .. '|' .. r.stderr) or ('nil|' .. err) end"
            ),
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        eval::<String>(&rt, "return seen")
    })
}

#[test]
fn run_answers_with_the_code_and_the_output() {
    assert_eq!(ran("{ 'run', 'echo', 'hola', 'che' }"), "0|hola che\n|");
    assert_eq!(ran("{ 'run', 'sh', '-c', 'echo out; echo err >&2; exit 3' }"), "3|out\n|err\n");
}

#[test]
fn run_feeds_its_input_even_past_what_the_pipes_hold() {
    let big = "x".repeat(1 << 20);
    let seen = ran(&format!("{{ 'run', 'cat', input = '{big}' }}"));
    assert_eq!(seen, format!("0|{big}|"));
}

#[test]
fn run_starts_in_the_directory_it_is_given() {
    let dir = scratch_dir("run-cwd");
    std::fs::write(dir.join("here.txt"), "").unwrap();
    let seen = ran(&format!("{{ 'run', 'ls', cwd = '{}' }}", dir.display()));
    assert_eq!(seen, "0|here.txt\n|");
}

#[test]
fn run_takes_a_range_of_a_buffer_as_its_input() {
    let request = "{ 'run', 'cat', input = { gauchito.buf.new('uno dos tres'), 4, 7 } }";
    assert_eq!(ran(&format!("(function() return {request} end)()")), "0|dos|");
}

#[test]
fn a_program_killed_by_a_signal_has_no_code() {
    assert!(ran("{ 'run', 'sh', '-c', 'kill -9 $$' }").starts_with("nil|"));
}

#[test]
fn a_program_that_cant_start_is_nil_and_a_message() {
    let seen = ran("{ 'run', 'gauchito-no-such-program' }");
    assert!(seen.starts_with("nil|gauchito-no-such-program: "), "{seen}");
}

#[test]
fn walk_answers_the_paths_under_a_folder() {
    run(async {
        let dir = scratch_dir("walk");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/a.txt"), "").unwrap();
        std::fs::write(dir.join(".hidden"), "").unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(
            &rt,
            "return function()
                 local paths = coroutine.yield({ 'walk', gauchito.argv[1], skip_hidden = true, exclude = { 'out' } })
                 seen = table.concat(paths, ' ')
                 local none, err = coroutine.yield({ 'walk', gauchito.argv[1] .. '/nope' })
                 seen = seen .. '|' .. tostring(none) .. ' ' .. err
             end",
        )
        .unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "sub/ sub/a.txt|nil missing");
    })
}

fn answered(source: &str) -> String {
    run(async {
        let dir = scratch_dir("engines");
        std::fs::write(dir.join("a.txt"), "hola\nchau hola\n").unwrap();
        let (rt, _keys) = runtime(vec![dir.display().to_string()]);
        boot(&rt, &format!("return function() {source} end")).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        eval::<String>(&rt, "return seen")
    })
}

#[test]
fn search_answers_the_spans_of_each_match_in_a_range() {
    let seen = answered(
        "local buf = gauchito.buf.new('año uno año dos')
         local all = coroutine.yield({ 'search', buf, 'a\\\\w+' })
         local some = coroutine.yield({ 'search', buf, '\\\\w+', 5, 12 })
         local none, err = coroutine.yield({ 'search', buf, '(' })
         seen = all[1].from .. '-' .. all[1].to .. ' ' .. all[2].from .. ' ' .. #some .. ' '
             .. tostring(none) .. ' ' .. tostring(err ~= nil)",
    );
    assert_eq!(seen, "0-4 9 2 nil true");
}

#[test]
fn a_search_from_inside_a_char_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        let source = "return function()
            coroutine.yield({ 'search', gauchito.buf.new('ñ'), 'x', 1 })
        end";
        boot(&rt, source).unwrap();
        until_done(&rt).await;
        let error = rt.error().unwrap();
        assert!(error.contains("position 1 is not a char boundary"), "{error}");
    })
}

#[test]
fn match_ranks_the_items_the_matcher_holds() {
    let seen = answered(
        "local m = gauchito.matcher.new({ 'src/main.rs', 'src/lib.rs', 'lib/x' }, { paths = true })
         local hits, total = coroutine.yield({ 'match', m, 'lib', 1 })
         seen = m.len .. ' ' .. total .. ' ' .. hits[1].index .. ' ' .. table.concat(hits[1].positions, ',')",
    );
    assert_eq!(seen, "3 2 2 4,5,6");
}

#[test]
fn cancelling_a_match_stops_its_worker() {
    let seen = answered(
        "local items = {}
         for i = 1, 200000 do items[i] = 'item number ' .. i end
         local m = gauchito.matcher.new(items)
         local co = coroutine.create(function() coroutine.yield({ 'match', m, 'nmbr', 5 }) seen = 'answered' end)
         coroutine.yield(co)
         coroutine.yield({ 'cancel', co })
         coroutine.yield({ 'sleep', 50 })
         seen = seen or 'cancelled'",
    );
    assert_eq!(seen, "cancelled");
}

#[test]
fn grep_answers_the_lines_that_match_under_a_folder() {
    let seen = answered(
        "local lines = coroutine.yield({ 'grep', gauchito.argv[1], 'hola' })
         local l = lines[2]
         seen = #lines .. ' ' .. l.path .. ':' .. l.line .. ':' .. l.column .. ' ' .. l.text",
    );
    assert_eq!(seen, "2 a.txt:1:5 chau hola");
}
