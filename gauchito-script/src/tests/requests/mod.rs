use super::*;

mod changed;
mod channel;
mod editorconfig;
mod entries;
mod grep;
mod input;
mod machine;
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
