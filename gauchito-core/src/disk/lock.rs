use std::fs;
use std::io;
use std::path::Path;

pub fn locked<T>(path: &Path, work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    locked_all(&[path], work)
}

pub fn locked_all<T>(paths: &[&Path], work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let mut folders: Vec<&Path> = paths.iter().map(|path| path.parent().unwrap_or(path)).collect();

    folders.sort();
    folders.dedup();

    let mut held = Vec::new();

    for folder in folders {
        match fs::File::open(folder) {
            Ok(dir) => {
                dir.lock()?;
                held.push(dir);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }

    work()
}
