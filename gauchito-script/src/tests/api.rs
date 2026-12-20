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
            assert!(error.contains(&format!("{what}: no terminal, since stdout isn't one")), "{error}");
        }
    })
}

#[test]
fn size_is_the_terminals_and_nil_without_one() {
    run(async {
        let source = r#"
            return function()
                size = { gauchito.size() }
            end
        "#;
        let (rt, _keys) = runtime(vec![]);

        boot(&rt, source).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<Vec<u16>>(&rt, "return size"), vec![10, 2]);

        let (rt, _keys) = runtime(vec![]);

        rt.load(source).unwrap();
        rt.start(None).unwrap();
        settle(&rt).await;
        assert_eq!(eval::<Vec<u16>>(&rt, "return size"), Vec::<u16>::new());
    })
}

#[test]
fn width_counts_the_cells_text_takes() {
    let (rt, _keys) = runtime(vec![]);
    assert_eq!(eval::<i64>(&rt, "return gauchito.width('añ日👍🏽e\\u{301}\\t')"), 7);
}

#[test]
fn os_is_the_clock_and_nothing_else() {
    let (rt, _keys) = runtime(vec![]);
    assert!(eval::<bool>(&rt, "return os.time() > 0 and os.clock() >= 0"));
    assert_eq!(eval::<String>(&rt, "return os.date('!%Y', 0)"), "1970");
}

#[test]
fn json_decodes_and_encodes_back_the_same_text() {
    let (rt, _keys) = runtime(vec![]);
    let text = r#"{"jsonrpc":"2.0","id":1,"result":{"items":[],"isIncomplete":false,"data":null,"params":{}}}"#;
    let source = format!("return gauchito.json.encode(gauchito.json.decode('{text}'))");

    let back: String = eval(&rt, &source);
    let back: serde_json::Value = serde_json::from_str(&back).unwrap();

    assert_eq!(back, serde_json::from_str::<serde_json::Value>(text).unwrap());
}

#[test]
fn json_null_and_array_mark_what_a_lua_table_cant_say() {
    let (rt, _keys) = runtime(vec![]);

    let decoded: bool = eval(&rt, "return gauchito.json.decode('{\"a\":null}').a == gauchito.json.null");
    let encoded: String =
        eval(&rt, "return gauchito.json.encode({ empty = gauchito.json.array({}), none = gauchito.json.null })");
    let encoded: serde_json::Value = serde_json::from_str(&encoded).unwrap();

    assert!(decoded);
    assert_eq!(encoded, serde_json::json!({ "empty": [], "none": null }));
}

#[test]
fn json_encodes_a_list_as_an_array_and_anything_else_as_an_object() {
    let (rt, _keys) = runtime(vec![]);

    let list: String = eval(&rt, "return gauchito.json.encode({ 1, 2, 3 })");
    let empty: String = eval(&rt, "return gauchito.json.encode({})");
    let named: String = eval(&rt, "return gauchito.json.encode({ x = 2 })");

    assert_eq!(list, "[1,2,3]");
    assert_eq!(empty, "{}");
    assert_eq!(named, r#"{"x":2}"#);
}

#[test]
fn json_that_doesnt_parse_is_nil_and_a_message_and_a_function_cant_be_encoded() {
    let (rt, _keys) = runtime(vec![]);

    let failed: String = eval(&rt, "local v, err = gauchito.json.decode('{') return tostring(v) .. '|' .. err");
    let error = rt
        .lua
        .load("return gauchito.json.encode({ f = function() end })")
        .set_environment(rt.env.clone())
        .eval::<String>();

    assert!(failed.starts_with("nil|EOF while parsing"), "{failed}");
    assert!(error.unwrap_err().to_string().contains("json.encode: "));
}

#[test]
fn dirs_are_where_gau_keeps_its_files() {
    let (rt, _keys) = runtime(vec![]);

    let home: String = eval(&rt, "return gauchito.dirs.home");
    let config: String = eval(&rt, "return gauchito.dirs.config");
    let state: String = eval(&rt, "return gauchito.dirs.state");
    let cache: String = eval(&rt, "return gauchito.dirs.cache");

    assert_eq!(home, gauchito_core::paths::home_dir().to_string_lossy());
    assert_eq!(config, gauchito_core::paths::config_dir().to_string_lossy());
    assert!(state.ends_with("/gauchito"), "{state}");
    assert!(cache.ends_with("/gauchito"), "{cache}");
}

#[test]
fn languages_is_helix_s_table_as_its_toml_says_it() {
    let (rt, _keys) = runtime(vec![]);
    let seen: String = eval(
        &rt,
        r#"
            local t = gauchito.languages()
            local rust
            for _, language in ipairs(t.language) do
                if language.name == 'rust' then rust = language end
            end
            return table.concat({
                rust['file-types'][1],
                rust['language-servers'][1],
                rust.roots[1],
                t['language-server']['rust-analyzer'].command,
                tostring(#t.language > 300),
            }, '|')
        "#,
    );

    assert_eq!(seen, "rs|rust-analyzer|Cargo.toml|rust-analyzer|true");
}

#[test]
fn toml_decode_reads_a_config_and_a_bad_one_is_nil_and_a_message() {
    let (rt, _keys) = runtime(vec![]);

    let check: String = eval(
        &rt,
        "return gauchito.toml.decode('[language-server.rust-analyzer.config]\\ncheck.command = \"clippy\"')['language-server']['rust-analyzer'].config.check.command",
    );
    let failed: String = eval(&rt, "local v, err = gauchito.toml.decode('a = ') return tostring(v) .. '|' .. err");

    assert_eq!(check, "clippy");
    assert!(failed.starts_with("nil|"), "{failed}");
}

#[test]
fn glob_matches_a_path_as_helix_s_file_types_globs_do() {
    let (rt, _keys) = runtime(vec![]);

    assert!(eval::<bool>(&rt, "return gauchito.glob('*SConstruct', 'src/SConstruct')"));
    assert!(eval::<bool>(&rt, "return gauchito.glob('.python_history', '.python_history')"));
    assert!(!eval::<bool>(&rt, "return gauchito.glob('*.rs', 'main.py')"));
}

#[test]
fn now_counts_the_milliseconds_since_gau_started_and_never_goes_back() {
    let (rt, _keys) = runtime(vec![]);
    let first = eval::<i64>(&rt, "return gauchito.now()");

    std::thread::sleep(std::time::Duration::from_millis(5));

    let second = eval::<i64>(&rt, "return gauchito.now()");

    assert!(first >= 0);
    assert!(second - first >= 5);
}

#[test]
fn exe_is_the_program_that_is_running() {
    let (rt, _keys) = runtime(vec![]);

    assert_eq!(eval::<String>(&rt, "return gauchito.exe"), std::env::current_exe().unwrap().to_string_lossy());
}

#[test]
fn json_refuses_a_string_that_is_not_text_wherever_it_is() {
    let (rt, _keys) = runtime(vec![]);

    for value in ["'a\\255'", "{ out = { 'a\\255' } }", "{ ['a\\255'] = 1 }"] {
        let source = format!("return gauchito.json.encode({value})");
        let said = rt.lua.load(&source).set_environment(rt.env.clone()).eval::<String>().unwrap_err().to_string();

        assert!(said.contains("json.encode: a string that is not utf-8"), "{value}: {said}");
    }

    assert_eq!(eval::<String>(&rt, "return gauchito.json.encode({ out = 'año' })"), r#"{"out":"año"}"#);
}
