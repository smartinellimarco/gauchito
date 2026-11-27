use super::*;

#[test]
fn a_missing_config_is_an_error() {
    let (rt, _keys) = runtime(vec![]);
    let err = rt.load_config(Path::new("/nonexistent/init.lua")).unwrap_err();
    assert!(err.to_string().starts_with("no config at /nonexistent/init.lua"), "{err}");
}

#[test]
fn a_config_that_returns_no_function_is_done_once_loaded() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "").unwrap();
        assert!(rt.done());
    })
}

#[test]
fn the_config_sees_argv_and_version() {
    let (rt, _keys) = runtime(vec!["--version".into()]);
    assert_eq!(eval::<String>(&rt, "return gauchito.argv[1]"), "--version");
    assert_eq!(eval::<String>(&rt, "return gauchito.version"), env!("CARGO_PKG_VERSION"));
}

#[test]
fn the_config_sees_the_language_and_none_of_the_host_libraries() {
    let (rt, _keys) = runtime(vec![]);
    for name in ["string", "table", "utf8", "math", "coroutine", "pcall"] {
        assert!(eval::<bool>(&rt, &format!("return {name} ~= nil")), "{name}");
    }
    for name in [
        "io",
        "debug",
        "package",
        "require",
        "load",
        "dofile",
        "loadfile",
        "_G",
        "print",
        "warn",
        "os.execute",
        "os.exit",
    ] {
        assert!(eval::<bool>(&rt, &format!("return {name} == nil")), "{name}");
    }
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
fn an_error_in_a_background_coroutine_leaves_the_main_one_running() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    coroutine.yield(coroutine.create(function() error('boom') end))
                    failure = coroutine.yield({ 'input' }).message
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(eval::<String>(&rt, "return failure").contains("boom"));
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn cancel_stops_the_wait_and_closes_the_coroutine() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                reached = false
                return function()
                    local co = coroutine.create(function()
                        coroutine.yield({ 'sleep', 5 })
                        reached = true
                    end)
                    coroutine.yield(co)
                    coroutine.yield({ 'cancel', co })
                    status = coroutine.status(co)
                    coroutine.yield({ 'sleep', 20 })
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return status"), "dead");
        assert!(!eval::<bool>(&rt, "return reached"));
    })
}

#[test]
fn cancel_kills_the_process_and_frees_the_reader() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                return function()
                    local running = coroutine.create(function()
                        coroutine.yield({ 'run', 'sleep', '30' })
                    end)
                    local reading = coroutine.create(function()
                        coroutine.yield({ 'input' })
                    end)
                    coroutine.yield(running)
                    coroutine.yield(reading)
                    coroutine.yield({ 'sleep', 1 })
                    coroutine.yield({ 'cancel', running })
                    coroutine.yield({ 'cancel', reading })
                    got = coroutine.yield({ 'input' }).ch
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return got"), "a");
    })
}

#[test]
fn a_coroutine_cant_cancel_itself() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'cancel', coroutine.running() }) end").unwrap();
        settle(&rt).await;
        assert!(rt.error().unwrap().contains("can't cancel itself"));
    })
}

#[test]
fn a_batch_that_overlaps_is_a_lua_error_and_changes_nothing() {
    let (rt, _keys) = runtime(vec![]);
    let message = eval::<String>(
        &rt,
        r#"
            buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, 'abc') })
            local ok, err = pcall(function()
                buf:apply({ gauchito.splice.new(0, 2, 'x'), gauchito.splice.new(1, 3, 'y') })
            end)
            return tostring(err)
            "#,
    );
    assert!(message.contains("overlap"), "{message}");
    assert_eq!(eval::<String>(&rt, "return buf:slice(0, 9)"), "abc");
}

#[test]
fn a_frame_at_the_top_level_is_a_lua_error() {
    let (rt, _keys) = runtime(vec![]);
    let error = rt.load("gauchito.frame()").unwrap_err().to_string();
    assert!(error.contains("frame: no terminal at the top level, or when stdout isn't one"));
}

#[test]
fn without_a_screen_the_terminal_calls_are_lua_errors() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        rt.load(
            r#"
                return function()
                    local _, frame = pcall(gauchito.frame)
                    local _, mouse = pcall(gauchito.mouse, true)
                    errors = { tostring(frame), tostring(mouse) }
                    coroutine.yield({ 'suspend' })
                end
                "#,
        )
        .unwrap();
        rt.start(None).unwrap();
        settle(&rt).await;
        let errors = eval::<Vec<String>>(&rt, "return errors");
        let suspend = rt.error().unwrap();
        for (error, what) in [&errors[0], &errors[1], &suspend].into_iter().zip(["frame", "mouse", "suspend"]) {
            assert!(
                error.contains(&format!("{what}: no terminal at the top level, or when stdout isn't one")),
                "{error}"
            );
        }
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
fn a_coroutine_handed_over_runs_while_the_caller_goes_on() {
    run(async {
        let (rt, keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                log = {}
                local function job()
                    coroutine.yield({ 'sleep', 30 })
                    table.insert(log, 'job done')
                end
                return function()
                    while true do
                        local key = coroutine.yield({ 'input' })
                        table.insert(log, key.ch)
                        if key.ch == 's' then coroutine.yield(coroutine.create(job)) end
                        if key.ch == 'q' then return end
                    end
                end
                "#,
        )
        .unwrap();
        keys.send(key('s')).unwrap();
        keys.send(key('a')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(log, ',')"), "s,a,job done");

        keys.send(key('q')).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<String>(&rt, "return table.concat(log, ',')"), "s,a,job done,q");
        assert!(rt.done());
    })
}

#[test]
fn returning_from_the_function_ends_the_run_while_others_wait() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                local function forever()
                    while true do coroutine.yield({ 'sleep', 1000000 }) end
                end
                return function()
                    coroutine.yield(coroutine.create(forever))
                    return
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert!(rt.done());
    })
}

#[test]
fn an_unknown_request_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'slep', 10 }) end").unwrap();
        assert!(rt.error().unwrap().contains("unknown request"));
    })
}

#[test]
fn pcall_catches_an_error_raised_after_a_wait() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                caught = nil
                return function()
                    local ok, err = pcall(function()
                        coroutine.yield({ 'sleep', 5 })
                        error('after the wait')
                    end)
                    caught = not ok and err:match('after the wait')
                end
                "#,
        )
        .unwrap();
        settle(&rt).await;
        assert_eq!(rt.error(), None);
        assert!(rt.done());
        assert_eq!(eval::<String>(&rt, "return caught"), "after the wait");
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
fn a_program_killed_by_a_signal_has_no_code() {
    assert!(ran("{ 'run', 'sh', '-c', 'kill -9 $$' }").starts_with("nil|"));
}

#[test]
fn a_program_that_cant_start_is_nil_and_a_message() {
    let seen = ran("{ 'run', 'gauchito-no-such-program' }");
    assert!(seen.starts_with("nil|gauchito-no-such-program: "), "{seen}");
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
fn a_coroutine_of_the_config_keeps_plain_lua_semantics() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(
            &rt,
            r#"
                got = {}
                return function()
                    local numbers = coroutine.wrap(function()
                        for i = 1, 3 do coroutine.yield(i) end
                    end)
                    for _ = 1, 3 do table.insert(got, numbers()) end
                end
                "#,
        )
        .unwrap();
        assert!(rt.done());
        assert_eq!(eval::<String>(&rt, "return table.concat(got, ',')"), "1,2,3");
    })
}

#[test]
fn kernels_walk_multibyte_text_by_byte_offsets() {
    let (rt, _keys) = runtime(vec![]);
    eval::<()>(
        &rt,
        r#"
            local buf = gauchito.buf.new()
            buf:apply({ gauchito.splice.new(0, 0, "ñandú añejo") })
            assert(buf:char_class(0) == 'word')
            assert(buf:right(7) == 8)
            assert(buf:right(8) == 9)
            assert(buf:left(11) == 9)
            assert(buf:char_class(7) == 'whitespace')
            assert(buf:col_of(11, 8) == 8)
            "#,
    );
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

#[test]
fn cwd_is_where_gau_started() {
    let (rt, _keys) = runtime(vec![]);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(eval::<String>(&rt, "return gauchito.cwd"), cwd.to_string_lossy());
}

#[test]
fn run_takes_a_range_of_a_buffer_as_its_input() {
    let request = "{ 'run', 'cat', input = { gauchito.buf.new('uno dos tres'), 4, 7 } }";
    assert_eq!(ran(&format!("(function() return {request} end)()")), "0|dos|");
}
