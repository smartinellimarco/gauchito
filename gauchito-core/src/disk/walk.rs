use std::fs;
use std::io;
use std::path::Path;

use anyhow::bail;
use ignore::{DirEntry, WalkBuilder};

// What a walk leaves out; nothing by default. `ignore` applies .gitignore in a repo, .ignore
// anywhere and git's global and exclude files, `exclude` drops entries by name.
#[derive(Default)]
pub struct Filter {
    pub depth: Option<usize>,
    pub ignore: bool,
    pub skip_hidden: bool,
    pub exclude: Vec<String>,
}

// Siblings come sorted by name, and an entry it can't read is left out, like rg does.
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

// Paths relative to `dir`, a folder ending in `/`.
pub fn walk(dir: &Path, filter: Filter) -> anyhow::Result<Vec<String>> {
    match fs::metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => bail!("missing"),
        Err(e) => return Err(e.into()),
        Ok(meta) if !meta.is_dir() => bail!("is not a folder"),
        Ok(_) => {}
    }
    let mut paths = Vec::new();
    for entry in entries(dir, filter) {
        let path = entry.path().strip_prefix(dir).expect("the walk stays under dir");
        if path.as_os_str().is_empty() {
            continue;
        }
        let mut path = path.to_string_lossy().into_owned();
        if entry.file_type().is_some_and(|t| t.is_dir()) {
            path.push('/');
        }
        paths.push(path);
    }
    Ok(paths)
}
