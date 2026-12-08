use super::*;

fn config(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
    for (name, source) in files {
        let path = dir.join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }

    dir.join("init.lua")
}

#[test]
fn a_module_is_a_file_next_to_the_config_and_answers_what_it_returns() {
    let dir = scratch_dir("module");
    let init = config(
        &dir,
        &[
            ("init.lua", "local ui = require('lib.ui') seen = ui.pad('a') .. '|'"),
            ("lib/ui.lua", "local ui = {} function ui.pad(text) return text .. ' ' end return ui"),
        ],
    );
    let (rt, _keys) = runtime(vec![]);

    rt.load_config(&init).unwrap();
    assert_eq!(eval::<String>(&rt, "return seen"), "a |");
}

#[test]
fn a_module_runs_once_and_keeps_its_globals_to_itself() {
    let dir = scratch_dir("module-once");
    let init = config(
        &dir,
        &[
            ("init.lua", "local a, b = require('count'), require('count') seen = { a == b, runs, a.n, own }"),
            ("count.lua", "own = 'mine' runs = (runs or 0) + 1 return { n = runs }"),
        ],
    );
    let (rt, _keys) = runtime(vec![]);

    rt.load_config(&init).unwrap();
    assert_eq!(
        eval::<String>(&rt, "return tostring(seen[1]) .. tostring(seen[2]) .. seen[3] .. tostring(seen[4])"),
        "truenil1nil"
    );
}

#[test]
fn a_module_has_the_closed_runtime_of_the_config() {
    let dir = scratch_dir("module-closed");
    let init = config(
        &dir,
        &[("init.lua", "seen = require('m')"), ("m.lua", "return { io == nil, load == nil, gauchito ~= nil }")],
    );
    let (rt, _keys) = runtime(vec![]);

    rt.load_config(&init).unwrap();
    assert!(eval::<bool>(&rt, "return seen[1] and seen[2] and seen[3]"));
}

#[test]
fn a_name_that_leaves_the_folder_is_an_error() {
    let dir = scratch_dir("module-name");

    for name in ["../m", "/etc/passwd", "a..b", "", "a/b"] {
        let init = config(&dir, &[("init.lua", &format!("require('{name}')"))]);
        let (rt, _keys) = runtime(vec![]);
        let err = rt.load_config(&init).unwrap_err().to_string();

        assert!(err.contains("is not a module name"), "{name}: {err}");
    }
}

#[test]
fn a_missing_module_and_one_that_requires_itself_are_errors() {
    let dir = scratch_dir("module-errors");
    let init = config(&dir, &[("init.lua", "require('nope')")]);
    let (rt, _keys) = runtime(vec![]);
    let err = rt.load_config(&init).unwrap_err().to_string();

    assert!(err.contains("require: ") && err.contains("nope.lua"), "{err}");

    let init = config(&dir, &[("init.lua", "require('a')"), ("a.lua", "require('b')"), ("b.lua", "require('a')")]);
    let (rt, _keys) = runtime(vec![]);
    let err = rt.load_config(&init).unwrap_err().to_string();

    assert!(err.contains("require: a requires itself"), "{err}");
}

#[test]
fn require_is_an_error_once_the_config_runs() {
    run(async {
        let dir = scratch_dir("module-late");
        let init =
            config(&dir, &[("init.lua", "return function() ok, err = pcall(require, 'm') end"), ("m.lua", "return 1")]);
        let (rt, _keys) = runtime(vec![]);

        rt.load_config(&init).unwrap();
        rt.start(None).unwrap();
        settle(&rt).await;
        assert!(eval::<String>(&rt, "return tostring(err)").contains("require: only at the top level of the config"));
    })
}

#[test]
fn a_config_run_from_a_string_has_no_modules() {
    let (rt, _keys) = runtime(vec![]);
    let err = rt.load("require('m')").unwrap_err().to_string();

    assert!(err.contains("require: the config has no folder"), "{err}");
}
