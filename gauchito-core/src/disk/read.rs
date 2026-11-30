use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::bail;

use super::stamp::Stamp;

// As many as the kernel follows before it gives up with ELOOP.
const LINKS: usize = 40;

// Where `path` really is, without asking the file itself: realpath on macOS asks the open file for
// its path, and a save renames the file aside for a moment, so a resolve in that moment answers the
// backup's name. The folder is made canonical, the name is kept, and each symlink is read by hand. A
// link that leads nowhere resolves to itself, as a missing file does.
pub fn resolve(path: &Path) -> anyhow::Result<PathBuf> {
    let first = locate(path)?;
    let mut real = first.clone();

    for _ in 0..LINKS {
        let Ok(target) = fs::read_link(&real) else {
            return Ok(real);
        };
        let Some(dir) = real.parent() else {
            return Ok(real);
        };

        let next = in_real_folder(&dir.join(target));

        if fs::symlink_metadata(&next).is_err() {
            return Ok(first);
        }

        real = next;
    }

    bail!("too many levels of symbolic links")
}

// The path with its folder canonical and its name as it is, so a symlink names itself.
pub fn locate(path: &Path) -> anyhow::Result<PathBuf> {
    Ok(in_real_folder(&std::path::absolute(path)?))
}

// The path with its folder canonical and its name as it is.
fn in_real_folder(path: &Path) -> PathBuf {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };

    match fs::canonicalize(dir) {
        Ok(dir) => dir.join(name),
        Err(_) => path.to_path_buf(),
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
