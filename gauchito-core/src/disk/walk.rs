use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::filter::{Filter, Selector};
use super::folder;

pub struct Walk {
    pub(super) root: PathBuf,
    selector: Selector,
}

impl Walk {
    pub fn new(dir: &Path, filter: Filter) -> anyhow::Result<Walk> {
        folder(dir)?;

        let root = fs::canonicalize(dir)?;
        let selector = Selector::new(&root, filter);

        Ok(Walk { root, selector })
    }

    pub fn run(self, cancelled: &AtomicBool, mut each: impl FnMut(String)) {
        self.entries(cancelled, &mut |path, kind| {
            let mut path = path.to_string_lossy().into_owned();

            if kind.is_dir() {
                path.push('/');
            }

            each(path);
        });
    }

    pub(super) fn entries(mut self, cancelled: &AtomicBool, each: &mut dyn FnMut(&Path, fs::FileType)) {
        visit(&self.root, Path::new(""), &mut self.selector, cancelled, each);
    }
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
