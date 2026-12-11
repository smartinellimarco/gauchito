use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::bail;
use ignore::{DirEntry, WalkBuilder};

#[derive(Default)]
pub struct Filter {
    pub depth: Option<usize>,
    pub ignore: bool,
    pub skip_hidden: bool,
    pub exclude: Vec<String>,
}

pub(super) fn entries(dir: &Path, filter: Filter) -> impl Iterator<Item = DirEntry> {
    let exclude = filter.exclude;

    WalkBuilder::new(dir)
        .standard_filters(filter.ignore)
        .hidden(filter.skip_hidden)
        .max_depth(filter.depth)
        .filter_entry(move |entry| !exclude.iter().any(|name| entry.file_name() == name.as_str()))
        .sort_by_file_name(Ord::cmp)
        .build()
        .flatten()
}

pub(super) fn folder(dir: &Path) -> anyhow::Result<()> {
    match fs::metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => bail!("missing"),
        Err(e) => Err(e.into()),
        Ok(meta) if !meta.is_dir() => bail!("is not a folder"),
        Ok(_) => Ok(()),
    }
}

pub fn walk(dir: &Path, filter: Filter) -> anyhow::Result<Vec<String>> {
    let mut paths = Vec::new();

    walk_each(dir, filter, &AtomicBool::new(false), |path| paths.push(path))?;

    Ok(paths)
}

pub fn walk_each(
    dir: &Path,
    filter: Filter,
    cancelled: &AtomicBool,
    mut each: impl FnMut(String),
) -> anyhow::Result<()> {
    folder(dir)?;

    for entry in entries(dir, filter) {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }

        let path = entry.path().strip_prefix(dir).expect("the walk stays under dir");

        if path.as_os_str().is_empty() {
            continue;
        }

        let mut path = path.to_string_lossy().into_owned();

        if entry.file_type().is_some_and(|t| t.is_dir()) {
            path.push('/');
        }

        each(path);
    }

    Ok(())
}
