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
         coroutine.yield(coroutine.create(function()
             local guest = coroutine.yield({ 'recv', door })
             local asked = coroutine.yield({ 'recv', guest, upto = '\\n' })
             coroutine.yield({ 'send', guest, asked:upper() })
             coroutine.yield({ 'close', guest })
         end))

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
fn a_socket_that_is_taken_missing_or_left_behind_answers_why() {
    let dir = scratch_dir("socket-why");
    let stale = dir.join("stale");

    drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());

    let text = seen(
        &format!(
            "local nobody, missing = coroutine.yield({{ 'connect', path }})
             local door = coroutine.yield({{ 'listen', path }})
             local again, taken = coroutine.yield({{ 'listen', path }})
             local nowhere, no_folder = coroutine.yield({{ 'listen', path .. 'x/y' }})
             local dead, left = coroutine.yield({{ 'connect', '{stale}' }})
             local old, there = coroutine.yield({{ 'listen', '{stale}' }})
             coroutine.yield({{ 'close', door }})
             local closed = coroutine.yield({{ 'recv', door }})
             local gone, after = coroutine.yield({{ 'connect', path }})
             seen = table.concat({{ missing, taken, no_folder, left, there, tostring(closed), after }}, '|')",
            stale = stale.display()
        ),
        &dir,
    );

    assert_eq!(text, "missing|exists|no folder|nobody listens|exists|nil|missing");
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
