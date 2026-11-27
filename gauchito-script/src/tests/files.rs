use super::*;

#[test]
fn indent_comes_back_as_a_style_and_a_size() {
    let (rt, _keys) = runtime(vec![]);
    let seen = eval::<String>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "a\n  b\n    c\n") })
            local spaces = buf:indent()
            local tabs = gauchito.buf.new()
            tabs:apply({ gauchito.splice.new(0, 0, "a\n\tb\n") })
            return spaces.style .. spaces.size .. '|' .. tabs:indent().style .. tostring(tabs:indent().size)
            "#,
    );
    assert_eq!(seen, "spaces2|tabsnil");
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
fn a_reload_through_replace_keeps_the_cursor_on_its_text() {
    run(async {
        let dir = scratch_dir("reload");
        let path = dir.join("moving.txt");
        std::fs::write(&path, "uno\ndos\n").unwrap();
        let (rt, keys) = runtime(vec![path.display().to_string()]);
        boot(
            &rt,
            r#"
                return function()
                    local path = gauchito.argv[1]
                    local buf = gauchito.buf.new((coroutine.yield({ 'read', path })))
                    local sel = gauchito.selection.new(buf)
                    sel:set({ { anchor = 5, head = 5 } })
                    coroutine.yield({ 'input' })
                    local ok = buf:replace((coroutine.yield({ 'read', path })))
                    seen = tostring(ok) .. '|' .. buf:slice(0, buf:len()) .. '|'
                        .. sel.ranges[sel.primary].head
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        std::fs::write(&path, "cero\nuno\ndos\n").unwrap();
        keys.send(key('x')).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "true|cero\nuno\ndos\n|10");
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
