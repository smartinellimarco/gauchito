use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static BACKUP_COUNT: AtomicUsize = AtomicUsize::new(0);

pub(super) enum Backup {
    None,
    Moved(PathBuf),
    Copied(PathBuf),
}

impl Backup {
    pub(super) fn take(path: &Path) -> anyhow::Result<Backup> {
        if !path.exists() {
            return Ok(Backup::None);
        }
        let backup = beside(path);
        if fs::metadata(path)?.nlink() > 1 {
            fs::copy(path, &backup)?;
            Ok(Backup::Copied(backup))
        } else {
            fs::rename(path, &backup)?;
            Ok(Backup::Moved(backup))
        }
    }

    pub(super) fn original<'a>(&'a self, path: &'a Path) -> Option<&'a Path> {
        match self {
            Backup::None => None,
            Backup::Moved(backup) => Some(backup),
            Backup::Copied(_) => Some(path),
        }
    }

    pub(super) fn finish(self, path: &Path) -> anyhow::Result<()> {
        match self {
            Backup::None => Ok(()),
            Backup::Moved(backup) => {
                let old = fs::metadata(&backup)?;
                let _ = std::os::unix::fs::chown(path, None, Some(old.gid()));
                fs::set_permissions(path, old.permissions())?;
                Ok(fs::remove_file(&backup)?)
            }
            Backup::Copied(backup) => Ok(fs::remove_file(&backup)?),
        }
    }

    // The recheck failed: the file holds someone else's write, so a copy stays out of it.
    pub(super) fn abort(self, path: &Path) {
        match self {
            Backup::None => {}
            Backup::Moved(backup) => {
                let _ = fs::rename(&backup, path);
            }
            Backup::Copied(backup) => {
                let _ = fs::remove_file(&backup);
            }
        }
    }

    pub(super) fn restore(self, path: &Path) {
        match self {
            Backup::None => {
                let _ = fs::remove_file(path);
            }
            Backup::Moved(backup) => {
                let _ = fs::rename(&backup, path);
            }
            Backup::Copied(backup) => {
                let _ = fs::copy(&backup, path);
                let _ = fs::remove_file(&backup);
            }
        }
    }
}

fn beside(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let n = BACKUP_COUNT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.gau-backup-{}-{n}", std::process::id()))
}
