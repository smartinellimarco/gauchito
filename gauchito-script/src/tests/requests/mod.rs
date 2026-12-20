use super::*;

mod changed;
mod channel;
mod editorconfig;
mod entries;
mod grep;
mod input;
mod r#match;
mod read;
mod run;
mod search;
mod socket;
mod spawn;
mod stat;
mod suspend;
mod walk;
mod watch;
mod write;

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
fn a_field_a_request_or_a_table_doesnt_have_is_an_error() {
    let cases = [
        ("coroutine.yield({ 'walk', '.', dpeth = 1 })", "walk: unknown field dpeth"),
        ("coroutine.yield({ 'sleep', 1, ms = 1 })", "sleep: unknown field ms"),
        ("gauchito.frame():text(0, 0, 'x', { revrese = true })", "style: unknown field revrese"),
        (
            "gauchito.buffer('x'):mark(gauchito.namespace(), { { from = 0, to = 1, gravty = {} } })",
            "buf:mark: unknown field gravty",
        ),
        (
            "gauchito.selection(gauchito.buffer('x')):set({ { anchor = 0, head = 0, col = 1 } })",
            "sel:set: unknown field col",
        ),
        ("gauchito.matcher({}, { path = true })", "matcher: unknown field path"),
    ];

    for (call, message) in cases {
        run(async {
            let (rt, _keys) = runtime(vec![]);

            boot_drawing(&rt, &format!("return function() {call} end"));
            settle(&rt).await;
            assert!(rt.error().unwrap().contains(message), "{call}: {:?}", rt.error());
        })
    }
}

#[test]
fn an_unknown_request_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'slep', 10 }) end").unwrap();
        assert!(rt.error().unwrap().contains("unknown request"));
    })
}

// One well formed request of each name. Nothing happens in any: an unknown field stops them all.
const WELL_FORMED: &[(&str, &str)] = &[
    ("input", ""),
    ("start", "function() gauchito.frame() end"),
    ("post", "{}"),
    ("cancel", "coroutine.create(function() end)"),
    ("suspend", ""),
    ("sleep", "1"),
    ("read", "dir .. '/no'"),
    ("write", "dir .. '/made', 'x', force = true"),
    ("stat", "dir"),
    ("realpath", "dir"),
    ("mkdir", "dir .. '/made'"),
    ("rename", "dir, dir .. '/made'"),
    ("copy", "dir, dir .. '/made'"),
    ("remove", "dir"),
    ("editorconfig", "dir .. '/a'"),
    ("changed", "dir, since = false"),
    ("run", "'touch', dir .. '/made'"),
    ("spawn", "'touch', dir .. '/made'"),
    ("send", "gauchito.channel(), 1"),
    ("recv", "gauchito.channel()"),
    ("close", "gauchito.channel()"),
    ("kill", "gauchito.channel()"),
    ("watch", "dir"),
    ("listen", "dir .. '/made'"),
    ("connect", "dir .. '/made'"),
    ("walk", "dir"),
    ("search", "gauchito.buffer('x'), 'x'"),
    ("match", "gauchito.matcher({ 'x' }), 'x', 1"),
    ("grep", "dir, 'x'"),
];

#[test]
fn every_request_refuses_a_field_it_doesnt_have_before_anything_happens() {
    let names: Vec<&str> = crate::requests::REQUESTS.iter().map(|(name, _)| *name).collect();
    let tried: Vec<&str> = WELL_FORMED.iter().map(|(name, _)| *name).collect();

    assert_eq!(tried, names);

    for (name, arguments) in WELL_FORMED {
        run(async {
            let dir = scratch_dir("unknown-field");
            let (rt, _keys) = runtime(vec![dir.display().to_string()]);

            boot(
                &rt,
                &format!(
                    "return function() local dir = gauchito.argv[1]; coroutine.yield({{ '{name}', {arguments} {} oops = 1 }}) end",
                    if arguments.is_empty() { "" } else { "," },
                ),
            )
            .unwrap();
            settle(&rt).await;
            assert!(rt.error().unwrap().contains(&format!("{name}: unknown field oops")), "{name}: {:?}", rt.error());
            assert!(dir.exists() && !dir.join("made").exists(), "{name}");
        })
    }
}

#[test]
fn a_misspelled_request_is_told_before_its_fields() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'slep', ms = 10 }) end").unwrap();
        assert!(rt.error().unwrap().contains("unknown request: slep"));
    })
}

#[test]
fn a_channel_takes_none_of_the_fields_a_stream_reads_by() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'recv', gauchito.channel(), upto = 'x' }) end").unwrap();
        assert!(rt.error().unwrap().contains("recv: unknown field upto"));
    })
}
