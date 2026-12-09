use super::*;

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
fn a_program_run_sees_the_env_it_was_given() {
    let seen = ran("{ 'run', 'sh', '-c', 'echo $GAU_TEST', env = { GAU_TEST = 'dos' } }");

    assert!(seen.contains("dos"), "{seen}");
}
