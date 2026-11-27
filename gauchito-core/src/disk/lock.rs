use std::fs;
use std::io;
use std::path::Path;

pub fn locked<T>(path: &Path, work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let dir = match fs::File::open(path.parent().unwrap_or(path)) {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return work(),
        Err(e) => return Err(e.into()),
    };

    dir.lock()?;

    work()
}
