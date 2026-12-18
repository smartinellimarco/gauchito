use super::*;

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
