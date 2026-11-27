use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::bail;

use super::stamp::Stamp;

pub fn resolve(path: &Path) -> anyhow::Result<PathBuf> {
    if let Ok(real) = fs::canonicalize(path) {
        return Ok(real);
    }

    let path = std::path::absolute(path)?;

    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => match fs::canonicalize(dir) {
            Ok(dir) => Ok(dir.join(name)),
            Err(_) => Ok(path),
        },
        _ => Ok(path),
    }
}

pub fn read(path: &Path) -> anyhow::Result<(Vec<u8>, Stamp)> {
    let meta = match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => bail!("missing"),
        Err(e) => return Err(e.into()),
        Ok(meta) if !meta.is_file() => bail!("is not a file"),
        Ok(meta) => meta,
    };
    let stamp = Stamp::of(&meta)?;

    Ok((fs::read(path)?, stamp))
}
