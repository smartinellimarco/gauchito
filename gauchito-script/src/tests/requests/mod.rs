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
fn an_unknown_request_is_an_error() {
    run(async {
        let (rt, _keys) = runtime(vec![]);
        boot(&rt, "return function() coroutine.yield({ 'slep', 10 }) end").unwrap();
        assert!(rt.error().unwrap().contains("unknown request"));
    })
}
