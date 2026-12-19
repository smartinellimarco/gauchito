use std::fs;
use std::path::PathBuf;

mod entries;
mod grep;
mod read;
mod refused;
mod save;
mod stamp;
mod walk;
mod watch;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gauchito-disk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    fs::create_dir_all(&dir).unwrap();

    dir
}

fn names(dir: &PathBuf) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();

    names.sort();

    names
}
