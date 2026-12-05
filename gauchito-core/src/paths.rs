use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("gauchito");
    }

    if let Some(home) = dirs::home_dir() {
        let dot_config = home.join(".config").join("gauchito");

        if dot_config.exists() {
            return dot_config;
        }
    }

    dirs::config_dir().expect("no config directory").join("gauchito")
}

pub fn init_file() -> PathBuf {
    config_dir().join("init.lua")
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().expect("no home directory")
}

pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}

pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache")
}

fn xdg(var: &str, under_home: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(dir) => PathBuf::from(dir).join("gauchito"),
        None => home_dir().join(under_home).join("gauchito"),
    }
}
