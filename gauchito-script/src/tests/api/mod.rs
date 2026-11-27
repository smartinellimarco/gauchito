use super::*;

mod buf;
mod frame;
mod os;
mod selection;
mod width;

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
fn cwd_is_where_gau_started() {
    let (rt, _keys) = runtime(vec![]);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(eval::<String>(&rt, "return gauchito.cwd"), cwd.to_string_lossy());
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
