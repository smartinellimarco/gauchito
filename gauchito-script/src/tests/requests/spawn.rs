use super::*;

fn failed(source: &str) -> String {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, &format!("return function() {source} end")).unwrap();
        settle(&rt).await;
        rt.error().unwrap()
    })
}

#[test]
fn recv_answers_up_to_and_with_upto() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'send', cat, 'uno\\ndos\\n' })
         local first = coroutine.yield({ 'recv', cat, upto = '\\n' })
         local second = coroutine.yield({ 'recv', cat, upto = '\\n' })
         seen = first .. second",
    );

    assert_eq!(seen, "uno\ndos\n");
}

#[test]
fn recv_cuts_a_header_and_then_a_body_of_n_bytes() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'send', cat, 'Content-Length: 4\\r\\n\\r\\nholaContent-Length: 4\\r\\n\\r\\nchau' })
         local header = coroutine.yield({ 'recv', cat, upto = '\\r\\n\\r\\n' })
         local body = coroutine.yield({ 'recv', cat, n = 4 })
         coroutine.yield({ 'recv', cat, upto = '\\r\\n\\r\\n' })
         local next = coroutine.yield({ 'recv', cat, n = 4 })
         seen = header .. '|' .. body .. '|' .. next",
    );

    assert_eq!(seen, "Content-Length: 4\r\n\r\n|hola|chau");
}

#[test]
fn recv_is_nil_once_the_program_ends_and_what_came_half_stays() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'send', cat, 'sin fin' })
         coroutine.yield({ 'close', cat })
         local got = coroutine.yield({ 'recv', cat, upto = '\\n' })
         local half = coroutine.yield({ 'recv', cat })
         seen = tostring(got) .. '|' .. half .. '|' .. tostring(coroutine.yield({ 'recv', cat }))",
    );

    assert_eq!(seen, "nil|sin fin|nil");
}

#[test]
fn send_takes_a_range_of_a_buffer() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'send', cat, { gauchito.buffer('uno dos tres'), 4, 7 } })
         seen = coroutine.yield({ 'recv', cat, n = 3 })",
    );

    assert_eq!(seen, "dos");
}

#[test]
fn a_cancelled_recv_keeps_what_it_read_for_the_next_one() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         local reader = coroutine.yield({ 'start', function()
             coroutine.yield({ 'recv', cat, upto = 'X' })
         end })
         coroutine.yield({ 'send', cat, 'ab' })
         coroutine.yield({ 'sleep', 50 })
         coroutine.yield({ 'cancel', reader })
         coroutine.yield({ 'send', cat, 'cX' })
         seen = coroutine.yield({ 'recv', cat, upto = 'X' })",
    );

    assert_eq!(seen, "abcX");
}

#[test]
fn kill_ends_a_program_that_never_exits_and_recv_is_nil() {
    let seen = answered(
        "local sleeper = coroutine.yield({ 'spawn', 'sleep', '60' })
         local ok = coroutine.yield({ 'kill', sleeper })
         local got = coroutine.yield({ 'recv', sleeper, n = 1 })
         local again = coroutine.yield({ 'kill', sleeper })
         seen = tostring(ok) .. '|' .. tostring(got) .. '|' .. tostring(again)",
    );

    assert_eq!(seen, "true|nil|true");
}

#[test]
fn two_coroutines_cant_read_the_same_program() {
    let error = failed(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'recv', cat, n = 1 })
         end })
         coroutine.yield({ 'sleep', 10 })
         coroutine.yield({ 'recv', cat, n = 1 })",
    );

    assert!(error.contains("recv: another coroutine is reading"), "{error}");
}

#[test]
fn recv_answers_what_arrived_and_with_all_everything_to_the_end() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'send', cat, 'uno' })
         local first = coroutine.yield({ 'recv', cat })
         coroutine.yield({ 'start', function()
             coroutine.yield({ 'send', cat, ' dos' })
             coroutine.yield({ 'sleep', 10 })
             coroutine.yield({ 'send', cat, ' tres' })
             coroutine.yield({ 'close', cat })
         end })
         local rest = coroutine.yield({ 'recv', cat, all = true })
         local more = coroutine.yield({ 'recv', cat, all = true })
         seen = first .. '|' .. rest .. '|' .. more .. '|' .. tostring(coroutine.yield({ 'recv', cat }))",
    );

    assert_eq!(seen, "uno| dos tres||nil");
}

#[test]
fn a_port_nobody_else_holds_is_still_read_to_its_end() {
    let seen = answered(
        "coroutine.yield({ 'start', function()
             for _ = 1, 10 do
                 coroutine.yield({ 'sleep', 5 })
                 collectgarbage()
             end
         end })
         seen = coroutine.yield({ 'recv', coroutine.yield({ 'spawn', 'sh', '-c', 'sleep 0.2; echo hola' }), all = true })",
    );

    assert_eq!(seen, "hola\n");
}

#[test]
fn recv_takes_one_option() {
    let error = failed(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'recv', cat, n = 1, all = true })",
    );

    assert!(error.contains("recv: one of a non empty upto, n or all"), "{error}");
}

#[test]
fn send_after_close_is_nil_and_closed() {
    let seen = answered(
        "local cat = coroutine.yield({ 'spawn', 'cat' })
         coroutine.yield({ 'close', cat })
         local ok, err = coroutine.yield({ 'send', cat, 'x' })
         seen = tostring(ok) .. '|' .. err",
    );

    assert_eq!(seen, "nil|closed");
}

#[test]
fn stderr_goes_to_the_end_of_the_file_it_is_given() {
    let dir = scratch_dir("spawn-stderr");
    let log = dir.join("server.log");
    std::fs::write(&log, "before\n").unwrap();

    answered(&format!(
        "local sh = coroutine.yield({{ 'spawn', 'sh', '-c', 'echo err >&2; echo out', stderr = '{}' }})
         coroutine.yield({{ 'recv', sh, upto = '\\n' }})
         coroutine.yield({{ 'recv', sh, n = 1 }})
         seen = ''",
        log.display()
    ));

    assert_eq!(std::fs::read_to_string(&log).unwrap(), "before\nerr\n");
}

#[test]
fn a_program_that_cant_start_is_nil_and_a_message() {
    let seen = answered(
        "local p, err = coroutine.yield({ 'spawn', 'gauchito-no-such-program' })
         seen = tostring(p) .. '|' .. err",
    );

    assert!(seen.starts_with("nil|gauchito-no-such-program: "), "{seen}");
}

#[test]
fn a_spawned_program_sees_the_env_it_was_given_on_top_of_gaus() {
    let seen = answered(
        "local sh = coroutine.yield({ 'spawn', 'sh', '-c', 'echo $GAU_TEST $HOME', env = { GAU_TEST = 'uno' } })
         seen = coroutine.yield({ 'recv', sh, upto = '\\n' })",
    );

    assert!(seen.starts_with("uno /"), "{seen}");
}

#[test]
fn stdout_is_refused_while_the_screen_has_the_terminal() {
    let message = failed("coroutine.yield({ 'send', gauchito.stdio, 'hola' })");

    assert!(message.contains("send: the screen has the terminal"), "{message}");
}
