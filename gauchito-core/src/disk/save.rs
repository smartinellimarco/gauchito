use std::fs;
use std::io::{self, Write};
use std::path::Path;

use anyhow::bail;

use super::backup::Backup;
use super::stamp::{Stamp, stamp};

pub fn make_folder(path: &Path) -> anyhow::Result<()> {
    Ok(fs::create_dir_all(path.parent().unwrap_or(path))?)
}

// `chunks` go to the file one after the other, so a rope's text is written without gathering it.
pub fn save(
    path: &Path,
    chunks: &[&[u8]],
    expected: Option<Stamp>,
    force: bool,
) -> anyhow::Result<Stamp> {
    check(path, expected, force)?;
    let backup = Backup::take(path)?;
    if let Err(e) = recheck(&backup, path, expected, force) {
        backup.abort(path);
        return Err(e);
    }
    match write(path, chunks) {
        Ok(written) => {
            backup.finish(path)?;
            sync_dir(path)?;
            Ok(written)
        }
        Err(e) => {
            backup.restore(path);
            Err(e)
        }
    }
}

fn check(path: &Path, expected: Option<Stamp>, force: bool) -> anyhow::Result<()> {
    if !path.parent().is_some_and(Path::is_dir) {
        bail!("no folder");
    }
    if !force && stamp(path)? != expected {
        bail!("changed on disk");
    }
    if path.exists() {
        writable(path)?;
    }
    Ok(())
}

fn writable(path: &Path) -> anyhow::Result<()> {
    match fs::OpenOptions::new().write(true).open(path) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => bail!("read only"),
        Err(e) => Err(e.into()),
    }
}

fn recheck(
    backup: &Backup,
    path: &Path,
    expected: Option<Stamp>,
    force: bool,
) -> anyhow::Result<()> {
    let Some(original) = backup.original(path) else {
        return Ok(());
    };
    if !force && stamp(original)? != expected {
        bail!("changed on disk");
    }
    Ok(())
}

fn write(path: &Path, chunks: &[&[u8]]) -> anyhow::Result<Stamp> {
    let mut file = io::BufWriter::new(fs::File::create(path)?);
    for chunk in chunks {
        file.write_all(chunk)?;
    }
    let file = file.into_inner()?;
    file.sync_all()?;
    Stamp::of(&file.metadata()?)
}

fn sync_dir(path: &Path) -> anyhow::Result<()> {
    match path.parent() {
        Some(dir) => Ok(fs::File::open(dir)?.sync_all()?),
        None => Ok(()),
    }
}
