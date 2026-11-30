use std::fs;
use std::io;
use std::path::Path;

use anyhow::bail;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

use super::lock::{locked, locked_all};
use super::save::make_folder;

pub fn create_folder(path: &Path, parents: bool) -> anyhow::Result<()> {
    has_folder(path, parents)?;

    locked(path, || match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => bail!("exists"),
        Err(e) => Err(e.into()),
    })
}

pub fn rename(from: &Path, to: &Path, parents: bool) -> anyhow::Result<()> {
    present(from)?;
    outside(from, to)?;
    has_folder(to, parents)?;

    locked_all(&[from, to], || match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => bail!("exists"),
        Err(Errno::NOENT) => bail!("missing"),
        Err(e) => Err(io::Error::from(e).into()),
    })
}

pub fn copy(from: &Path, to: &Path, parents: bool) -> anyhow::Result<()> {
    present(from)?;
    outside(from, to)?;
    has_folder(to, parents)?;

    locked_all(&[from, to], || {
        present(from)?;
        absent(to)?;

        copy_entry(from, to)
    })
}

pub fn remove(path: &Path) -> anyhow::Result<()> {
    locked(path, || {
        let meta = present(path)?;

        if meta.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }

        Ok(())
    })
}

fn copy_entry(from: &Path, to: &Path) -> anyhow::Result<()> {
    let meta = fs::symlink_metadata(from)?;

    if meta.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;

        return Ok(());
    }

    if meta.is_dir() {
        fs::create_dir(to)?;

        for entry in fs::read_dir(from)? {
            let entry = entry?;

            copy_entry(&entry.path(), &to.join(entry.file_name()))?;
        }

        fs::set_permissions(to, meta.permissions())?;

        return Ok(());
    }

    fs::copy(from, to)?;

    Ok(())
}

fn has_folder(path: &Path, parents: bool) -> anyhow::Result<()> {
    if parents {
        make_folder(path)?;
    }

    if !path.parent().is_some_and(Path::is_dir) {
        bail!("no folder");
    }

    Ok(())
}

fn present(path: &Path) -> anyhow::Result<fs::Metadata> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => bail!("missing"),
        Err(e) => Err(e.into()),
    }
}

fn absent(path: &Path) -> anyhow::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        bail!("exists");
    }

    Ok(())
}

fn outside(from: &Path, to: &Path) -> anyhow::Result<()> {
    if to != from && to.starts_with(from) {
        bail!("inside itself");
    }

    Ok(())
}
