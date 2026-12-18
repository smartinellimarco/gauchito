use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn init_file() -> PathBuf {
    config_dir().join("init.lua")
}

pub fn home_dir() -> PathBuf {
    std::env::home_dir().expect("no home directory")
}

pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}

pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache")
}

// The XDG Base Directory rule (https://specifications.freedesktop.org/basedir-spec/latest/): the
// variable when it holds an absolute path, its default under home when it is unset, empty or
// relative.
fn xdg(var: &str, under_home: &str) -> PathBuf {
    let set = std::env::var_os(var).map(PathBuf::from);

    match set {
        Some(dir) if dir.is_absolute() => dir.join("gauchito"),
        _ => home_dir().join(under_home).join("gauchito"),
    }
}
