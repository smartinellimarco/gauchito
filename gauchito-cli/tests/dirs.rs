use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

fn dirs(home: &Path, xdg: &[(&str, &str)]) -> String {
    let config = home.join("print.lua");

    std::fs::write(
        &config,
        "return function()
             local d = gauchito.dirs
             coroutine.yield({ 'send', gauchito.stdio, d.config .. ' ' .. d.state .. ' ' .. d.cache })
             coroutine.yield({ 'close', gauchito.stdio })
         end",
    )
    .unwrap();

    let mut gau = Command::new(env!("CARGO_BIN_EXE_gau"));

    gau.arg("-c").arg(&config).env("HOME", home).stdin(Stdio::null()).stdout(Stdio::piped());

    for var in ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"] {
        gau.env_remove(var);
    }

    for (var, value) in xdg {
        gau.env(var, value);
    }

    let mut gau = gau.spawn().unwrap();
    let mut out = String::new();

    gau.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    gau.wait().unwrap();

    out
}

#[test]
fn the_folders_follow_the_xdg_rule_on_every_system() {
    let home = std::env::temp_dir().join(format!("gau-dirs-{}", std::process::id()));

    std::fs::create_dir_all(&home).unwrap();

    let h = home.display();
    let defaults = format!("{h}/.config/gauchito {h}/.local/state/gauchito {h}/.cache/gauchito");

    assert_eq!(dirs(&home, &[]), defaults);
    assert_eq!(
        dirs(&home, &[("XDG_CONFIG_HOME", ""), ("XDG_STATE_HOME", "state"), ("XDG_CACHE_HOME", "./cache")]),
        defaults
    );
    assert_eq!(
        dirs(&home, &[("XDG_CONFIG_HOME", "/c"), ("XDG_STATE_HOME", "/s"), ("XDG_CACHE_HOME", "/k")]),
        "/c/gauchito /s/gauchito /k/gauchito"
    );
}
