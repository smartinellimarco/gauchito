use std::ffi::CString;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::bail;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

mod filter;
mod grep;
mod walk;
mod watch;

pub use filter::Filter;
pub use grep::{Grep, Hit};
pub use walk::Walk;
pub use watch::{Change, TreeWatcher, Watcher};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Missing,
    NotAFile,
    NotAFolder,
    Changed,
    ReadOnly,
    NoFolder,
    Exists,
    InsideItself,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let words = match self {
            Refused::Missing => "missing",
            Refused::NotAFile => "is not a file",
            Refused::NotAFolder => "is not a folder",
            Refused::Changed => "changed on disk",
            Refused::ReadOnly => "read only",
            Refused::NoFolder => "no folder",
            Refused::Exists => "exists",
            Refused::InsideItself => "inside itself",
        };

        f.write_str(words)
    }
}

impl std::error::Error for Refused {}

// What is at a path, as stat(2) and lstat(2) answer it: a name that isn't there and a part of the
// path that is a file both mean nothing
// (https://man7.org/linux/man-pages/man7/path_resolution.7.html).
fn look(path: &Path, follow: bool) -> io::Result<Option<fs::Metadata>> {
    let found = if follow { fs::metadata(path) } else { fs::symlink_metadata(path) };

    match found {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    fn of(meta: &fs::Metadata) -> anyhow::Result<Stamp> {
        Ok(Stamp { modified: meta.modified()?, len: meta.len() })
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.modified.duration_since(UNIX_EPOCH) {
            Ok(after) => write!(f, "{}:{}", after.as_nanos(), self.len),
            Err(before) => write!(f, "-{}:{}", before.duration().as_nanos(), self.len),
        }
    }
}

pub struct NotAStamp;

impl FromStr for Stamp {
    type Err = NotAStamp;

    fn from_str(text: &str) -> Result<Stamp, NotAStamp> {
        let (modified, len) = text.split_once(':').ok_or(NotAStamp)?;
        let len = len.parse().map_err(|_| NotAStamp)?;
        let modified = match modified.strip_prefix('-') {
            Some(before) => UNIX_EPOCH.checked_sub(span(before)?),
            None => UNIX_EPOCH.checked_add(span(modified)?),
        };

        Ok(Stamp { modified: modified.ok_or(NotAStamp)?, len })
    }
}

fn span(nanos: &str) -> Result<Duration, NotAStamp> {
    let nanos: u128 = nanos.parse().map_err(|_| NotAStamp)?;
    let secs = u64::try_from(nanos / 1_000_000_000).map_err(|_| NotAStamp)?;

    Ok(Duration::new(secs, (nanos % 1_000_000_000) as u32))
}

pub fn stamp(path: &Path) -> anyhow::Result<Option<Stamp>> {
    match look(path, true)? {
        Some(meta) => Ok(Some(Stamp::of(&meta)?)),
        None => Ok(None),
    }
}

// A link is followed to the end, as the kernel follows it to create the file it names, so a link
// that leads nowhere names one more missing file
// (https://man7.org/linux/man-pages/man7/path_resolution.7.html).
pub fn resolve(path: &Path) -> anyhow::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(real) => Ok(real),
        Err(e) if e.kind() == io::ErrorKind::NotFound => match fs::read_link(path) {
            Ok(target) => resolve(&path.with_file_name(target)),
            Err(_) => locate(path),
        },
        Err(e) => Err(e.into()),
    }
}

// The real path and the folder to watch for it: a folder is watched itself, anything else in the
// folder it is in.
pub fn watched(path: &Path) -> anyhow::Result<(PathBuf, PathBuf)> {
    let real = resolve(path)?;
    let is_dir = look(&real, true)?.is_some_and(|meta| meta.is_dir());
    let folder = match real.parent() {
        Some(parent) if !is_dir => parent.to_path_buf(),
        _ => real.clone(),
    };

    Ok((real, folder))
}

// The folder a write to `path` works in: the nearest one above it that is already there, since
// `parents` makes the rest inside it.
pub fn works_in(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;

    path.ancestors().skip(1).find_map(|folder| fs::canonicalize(folder).ok())
}

// The folders that are there go through the system, and the rest stays as written, as the kernel
// reads `..` in it only once its folder exists.
fn locate(path: &Path) -> anyhow::Result<PathBuf> {
    let path = std::path::absolute(path)?;

    for folder in path.ancestors().skip(1) {
        if let Ok(real) = fs::canonicalize(folder) {
            return Ok(real.join(path.strip_prefix(folder)?));
        }
    }

    Ok(path)
}

pub fn read(path: &Path) -> anyhow::Result<(Vec<u8>, Stamp)> {
    let meta = match look(path, true)? {
        None => bail!(Refused::Missing),
        Some(meta) if !meta.is_file() => bail!(Refused::NotAFile),
        Some(meta) => meta,
    };
    let stamp = Stamp::of(&meta)?;

    Ok((fs::read(path)?, stamp))
}

// The preconditions of a conditional write in HTTP: none, If-None-Match: * and If-Match
// (https://www.rfc-editor.org/rfc/rfc9110#section-13).
pub enum Expected {
    Anything,
    Nothing,
    Stamp(Stamp),
}

impl Expected {
    fn admits(&self, found: Option<Stamp>) -> bool {
        match self {
            Expected::Anything => true,
            Expected::Nothing => found.is_none(),
            Expected::Stamp(known) => found == Some(*known),
        }
    }
}

pub fn save(path: &Path, chunks: &[&[u8]], expected: Expected, parents: bool) -> anyhow::Result<Stamp> {
    has_folder(path, parents)?;

    if !expected.admits(stamp(path)?) {
        bail!(Refused::Changed);
    }

    let file = match fs::File::create(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => bail!(Refused::ReadOnly),
        Err(e) => return Err(e.into()),
    };
    let mut file = io::BufWriter::new(file);

    for chunk in chunks {
        file.write_all(chunk)?;
    }

    let file = file.into_inner()?;

    // The slow part of a save: it waits until the disk holds the bytes, so a save that answered
    // survives a power cut.
    file.sync_all()?;

    Stamp::of(&file.metadata()?)
}

pub fn create_folder(path: &Path, parents: bool) -> anyhow::Result<()> {
    has_folder(path, parents)?;

    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => bail!(Refused::Exists),
        Err(e) => Err(e.into()),
    }
}

pub fn rename(from: &Path, to: &Path, parents: bool) -> anyhow::Result<()> {
    present(from)?;
    outside(from, to)?;
    has_folder(to, parents)?;

    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => bail!(Refused::Exists),
        Err(Errno::NOENT) => bail!(Refused::Missing),
        Err(e) => Err(io::Error::from(e).into()),
    }
}

pub fn copy(from: &Path, to: &Path, parents: bool) -> anyhow::Result<()> {
    present(from)?;
    outside(from, to)?;
    has_folder(to, parents)?;
    absent(to)?;

    let mut folders = Vec::new();

    copy_entry(from, to, &mut folders)?;

    for (folder, permissions) in folders {
        fs::set_permissions(folder, permissions)?;
    }

    Ok(())
}

pub fn remove(path: &Path) -> anyhow::Result<()> {
    let meta = present(path)?;

    if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }

    Ok(())
}

type Folders = Vec<(PathBuf, fs::Permissions)>;

// A folder's permissions wait in `folders`, the inner ones first, until everything is copied: a
// read-only folder takes no entries, and gives none back when a copy that failed is removed.
fn copy_entry(from: &Path, to: &Path, folders: &mut Folders) -> anyhow::Result<()> {
    let meta = fs::symlink_metadata(from)?;

    if meta.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;

        return Ok(());
    }

    if meta.is_dir() {
        fs::create_dir(to)?;

        if let Err(e) = copy_inside(from, to, folders) {
            let _ = fs::remove_dir_all(to);

            return Err(e);
        }

        folders.push((to.to_path_buf(), meta.permissions()));

        return Ok(());
    }

    if meta.file_type().is_fifo() {
        make_fifo(to)?;
        fs::set_permissions(to, meta.permissions())?;

        return Ok(());
    }

    if !meta.is_file() {
        return Err(io::Error::from(Errno::OPNOTSUPP).into());
    }

    if let Err(e) = fs::copy(from, to) {
        let _ = fs::remove_file(to);

        return Err(e.into());
    }

    Ok(())
}

fn copy_inside(from: &Path, to: &Path, folders: &mut Folders) -> anyhow::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;

        copy_entry(&entry.path(), &to.join(entry.file_name()), folders)?;
    }

    Ok(())
}

// mkfifo(3), as `cp -R` copies a FIFO: opening one to read it waits for a writer
// (https://pubs.opengroup.org/onlinepubs/9799919799/utilities/cp.html).
fn make_fifo(path: &Path) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;

    if unsafe { libc::mkfifo(path.as_ptr(), 0o600) } != 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(())
}

fn has_folder(path: &Path, parents: bool) -> anyhow::Result<()> {
    let path = std::path::absolute(path)?;
    let folder = path.parent().unwrap_or(&path);

    if parents {
        fs::create_dir_all(folder)?;
    }

    match look(folder, true)? {
        Some(meta) if meta.is_dir() => Ok(()),
        _ => bail!(Refused::NoFolder),
    }
}

fn folder(path: &Path) -> anyhow::Result<()> {
    match look(path, true)? {
        None => bail!(Refused::Missing),
        Some(meta) if !meta.is_dir() => bail!(Refused::NotAFolder),
        Some(_) => Ok(()),
    }
}

fn present(path: &Path) -> anyhow::Result<fs::Metadata> {
    match look(path, false)? {
        Some(meta) => Ok(meta),
        None => bail!(Refused::Missing),
    }
}

fn absent(path: &Path) -> anyhow::Result<()> {
    match look(path, false)? {
        Some(_) => bail!(Refused::Exists),
        None => Ok(()),
    }
}

fn outside(from: &Path, to: &Path) -> anyhow::Result<()> {
    let from = locate(from)?;
    let to = locate(to)?;

    if to != from && to.starts_with(&from) {
        bail!(Refused::InsideItself);
    }

    Ok(())
}

#[cfg(test)]
mod tests;
