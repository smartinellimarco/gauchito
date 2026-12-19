use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::filter::{Filter, Selector};
use super::folder;

pub fn walk(dir: &Path, filter: Filter, cancelled: &AtomicBool, mut each: impl FnMut(String)) -> anyhow::Result<()> {
    folder(dir)?;

    entries(dir, filter, cancelled, &mut |path, kind| {
        let mut path = path.to_string_lossy().into_owned();

        if kind.is_dir() {
            path.push('/');
        }

        each(path);
    })
}

pub(super) fn entries(
    dir: &Path,
    filter: Filter,
    cancelled: &AtomicBool,
    each: &mut dyn FnMut(&Path, fs::FileType),
) -> anyhow::Result<()> {
    let root = fs::canonicalize(dir)?;
    let mut selector = Selector::new(&root, filter);

    visit(&root, Path::new(""), &mut selector, cancelled, each);

    Ok(())
}

fn visit(
    root: &Path,
    folder: &Path,
    selector: &mut Selector,
    cancelled: &AtomicBool,
    each: &mut dyn FnMut(&Path, fs::FileType),
) {
    let Ok(read) = fs::read_dir(root.join(folder)) else {
        return;
    };
    let mut found: Vec<fs::DirEntry> = read.flatten().collect();

    found.sort_by_key(|entry| entry.file_name());

    for entry in found {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }

        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = folder.join(entry.file_name());

        if !selector.shows(&path, kind.is_dir()) {
            continue;
        }

        each(&path, kind);

        if kind.is_dir() && selector.goes_into(&path) {
            visit(root, &path, selector, cancelled, each);
        }
    }
}
