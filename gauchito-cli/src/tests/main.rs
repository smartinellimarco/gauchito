use crate::{Cli, parse};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_host_keeps_its_flags_and_hands_the_rest_to_the_config() {
    assert_eq!(
        parse(args(&[
            "notes.txt",
            "-c",
            "init.lua",
            "--debug",
            "--",
            "-c",
            "x"
        ]))
        .unwrap(),
        Cli {
            version: false,
            config: Some("init.lua".into()),
            rest: args(&["notes.txt", "--debug", "-c", "x"]),
        }
    );
}

#[test]
fn version_is_the_hosts_and_after_dashes_it_goes_to_the_config() {
    assert!(parse(args(&["--version"])).unwrap().version);
    let cli = parse(args(&["--", "--version"])).unwrap();
    assert!(!cli.version);
    assert_eq!(cli.rest, args(&["--version"]));
}

#[test]
fn a_flag_without_its_value_is_an_error() {
    assert!(parse(args(&["-c"])).is_err());
}
