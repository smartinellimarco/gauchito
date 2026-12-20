use super::*;

fn seen(source: &str, dir: &Path) -> String {
    run(async {
        let (rt, _keys) = runtime(vec![dir.join("s").display().to_string()]);

        boot(&rt, &format!("return function() local path = gauchito.argv[1]\n{source}\nend")).unwrap();
        until_done(&rt).await;
        assert_eq!(rt.error(), None);

        rt.lua.load("return seen").set_environment(rt.env.clone()).eval().unwrap()
    })
}

#[test]
fn what_one_end_of_a_socket_sends_the_other_reads_in_both_directions() {
    let text = seen(
        "local door = coroutine.yield({ 'listen', path })
         coroutine.yield({ 'start', function()
             local guest = coroutine.yield({ 'recv', door })
             local asked = coroutine.yield({ 'recv', guest, upto = '\\n' })
             coroutine.yield({ 'send', guest, asked:upper() })
             coroutine.yield({ 'close', guest })
         end })

         local there = coroutine.yield({ 'connect', path })
         coroutine.yield({ 'send', there, 'hola\\n' })
         local answer = coroutine.yield({ 'recv', there, n = 5 })
         local ended = coroutine.yield({ 'recv', there, n = 1 })
         seen = answer .. tostring(ended)",
        &scratch_dir("socket-talk"),
    );

    assert_eq!(text, "HOLA\nnil");
}

#[test]
fn a_listener_takes_each_connection_in_turn() {
    let text = seen(
        "local door = coroutine.yield({ 'listen', path })
         local one = coroutine.yield({ 'connect', path })
         local two = coroutine.yield({ 'connect', path })
         coroutine.yield({ 'send', one, '1' })
         coroutine.yield({ 'send', two, '2' })
         local first = coroutine.yield({ 'recv', door })
         local second = coroutine.yield({ 'recv', door })
         seen = coroutine.yield({ 'recv', first, n = 1 }) .. coroutine.yield({ 'recv', second, n = 1 })",
        &scratch_dir("socket-turns"),
    );

    assert_eq!(text, "12");
}

#[test]
fn a_socket_that_is_taken_or_missing_answers_why() {
    let dir = scratch_dir("socket-why");
    let file = dir.join("file");

    std::fs::write(&file, "").unwrap();

    let text = seen(
        &format!(
            "local nobody, missing = coroutine.yield({{ 'connect', path }})
             local door = coroutine.yield({{ 'listen', path }})
             local again, taken = coroutine.yield({{ 'listen', path }})
             local nowhere, no_folder = coroutine.yield({{ 'listen', path .. 'x/y' }})
             local other, there = coroutine.yield({{ 'listen', '{file}' }})
             coroutine.yield({{ 'close', door }})
             local closed = coroutine.yield({{ 'recv', door }})
             local gone, after = coroutine.yield({{ 'connect', path }})
             seen = table.concat({{ missing, taken, no_folder, there, tostring(closed), after }}, '|')",
            file = file.display()
        ),
        &dir,
    );

    assert_eq!(text, "missing|exists|no folder|exists|nil|missing");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
}

#[test]
fn listen_takes_over_a_socket_whose_listener_died() {
    let dir = scratch_dir("socket-stale");

    // One that listened would live on in a program another test starts meanwhile.
    tokio::net::UnixSocket::new_stream().unwrap().bind(dir.join("s")).unwrap();

    let text = seen(
        "local dead, left = coroutine.yield({ 'connect', path })
         local door = coroutine.yield({ 'listen', path })
         local there = coroutine.yield({ 'connect', path })
         seen = left .. '|' .. tostring(door ~= nil and there ~= nil)",
        &dir,
    );

    assert_eq!(text, "nobody listens|true");
}

#[test]
fn closing_a_listener_wakes_whoever_waits_for_a_connection() {
    let text = seen(
        "local door = coroutine.yield({ 'listen', path })
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'close', door })
         end })
         local guest = coroutine.yield({ 'recv', door })
         seen = tostring(guest)",
        &scratch_dir("socket-close"),
    );

    assert_eq!(text, "nil");
}

#[test]
fn a_closed_listener_leaves_nothing_behind_and_its_path_can_be_listened_on_again() {
    let dir = scratch_dir("socket-clean");
    let text = seen(
        "local door = coroutine.yield({ 'listen', path })
         local taken, why = coroutine.yield({ 'listen', path })
         coroutine.yield({ 'close', door })
         local again = coroutine.yield({ 'listen', path })
         local there = coroutine.yield({ 'connect', path })
         coroutine.yield({ 'close', again })
         seen = tostring(taken) .. '|' .. why .. '|' .. tostring(there ~= nil)",
        &dir,
    );

    assert_eq!(text, "nil|exists|true");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn a_path_too_long_for_a_socket_says_so() {
    let dir = scratch_dir("socket-long").join("x".repeat(200));

    std::fs::create_dir_all(&dir).unwrap();

    let text = seen(
        "local door, why = coroutine.yield({ 'listen', path })
         seen = tostring(door) .. '|' .. why",
        &dir,
    );

    assert_eq!(text, "nil|too long");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn a_socket_is_not_a_program_to_kill() {
    let dir = scratch_dir("socket-kill");
    let error = run(async {
        let (rt, _keys) = runtime(vec![dir.join("s").display().to_string()]);

        boot(&rt, "return function() coroutine.yield({ 'kill', coroutine.yield({ 'listen', gauchito.argv[1] }) }) end")
            .unwrap();
        settle(&rt).await;

        rt.error().unwrap()
    });

    assert!(error.contains("kill: not a program"), "{error}");
}

#[test]
fn whoever_waits_for_a_connection_waits_in_line() {
    let text = seen(
        "local door, got = coroutine.yield({ 'listen', path }), {}
         for name = 1, 3 do
             coroutine.yield({ 'start', function()
                 local guest = coroutine.yield({ 'recv', door })
                 got[#got + 1] = name .. tostring(guest ~= nil)
             end })
         end
         coroutine.yield({ 'sleep', 10 })
         local one = coroutine.yield({ 'connect', path })
         coroutine.yield({ 'sleep', 10 })
         local two = coroutine.yield({ 'connect', path })
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'close', door })
         coroutine.yield({ 'sleep', 10 })
         seen = table.concat(got, ' ')",
        &scratch_dir("socket-line"),
    );

    assert_eq!(text, "1true 2true 3false");
}

#[test]
fn a_listener_closed_before_its_reader_starts_waiting_still_wakes_it() {
    let text = seen(
        "local door = coroutine.yield({ 'listen', path })
         coroutine.yield({ 'start', function()
             seen = tostring(coroutine.yield({ 'recv', door }))
         end })
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'close', door })
         end })
         coroutine.yield({ 'sleep', 20 })",
        &scratch_dir("socket-close-first"),
    );

    assert_eq!(text, "nil");
}

#[test]
fn a_cancelled_reader_leaves_the_connection_for_the_next_one() {
    let dir = scratch_dir("socket-cancelled");
    let path = dir.join("s").display().to_string();

    run(async {
        let (rt, _keys) = runtime(vec![path.clone()]);

        boot(
            &rt,
            "return function()
                 local door = coroutine.yield({ 'listen', gauchito.argv[1] })
                 reader = coroutine.yield({ 'start', function() coroutine.yield({ 'recv', door }) end })
                 coroutine.yield({ 'input', only = 'go' })
                 coroutine.yield({ 'cancel', reader })
                 local guest = coroutine.yield({ 'recv', door })
                 seen = coroutine.yield({ 'recv', guest, n = 4 })
             end",
        )
        .unwrap();
        rt.run_ready();

        let go = rt.lua.load("return { kind = 'go' }").eval().unwrap();

        rt.host.post(crate::Event::Posted(go));
        tokio::time::sleep(Duration::from_millis(5)).await;

        let mut there = std::os::unix::net::UnixStream::connect(&path).unwrap();

        std::io::Write::write_all(&mut there, b"hola").unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;

        until_done(&rt).await;
        assert_eq!(rt.error(), None);
        assert_eq!(eval::<String>(&rt, "return seen"), "hola");
    })
}
