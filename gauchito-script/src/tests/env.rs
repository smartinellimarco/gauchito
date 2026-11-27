use super::*;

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
fn os_is_the_clock_and_nothing_else() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(&rt, "return os.time() > 0 and os.clock() >= 0"));
    assert_eq!(eval::<String>(&rt, "return os.date('!%Y', 0)"), "1970");
}

#[test]
fn cwd_is_where_gau_started() {
    let (rt, _keys) = runtime(vec![]);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(eval::<String>(&rt, "return gauchito.cwd"), cwd.to_string_lossy());
}

#[test]
fn width_counts_the_cells_text_takes() {
    let (rt, _keys) = runtime(vec![]);
    assert_eq!(eval::<i64>(&rt, "return gauchito.width('añ日👍🏽e\\u{301}\\t')"), 7);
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
