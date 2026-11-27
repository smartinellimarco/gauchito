use super::*;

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
