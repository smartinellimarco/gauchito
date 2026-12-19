use std::collections::HashMap;
use std::fs;
use std::iter::successors;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

#[derive(Default)]
pub struct Filter {
    pub depth: Option<usize>,
    pub ignore: bool,
    pub skip_hidden: bool,
    pub exclude: Vec<String>,
}

struct Folder {
    ignore: Gitignore,
    gitignore: Gitignore,
    repository_exclude: Option<Gitignore>,
    above: Option<Arc<Folder>>,
}

pub(super) struct Selector {
    root: PathBuf,
    filter: Filter,
    global: Gitignore,
    folders: HashMap<PathBuf, Arc<Folder>>,
}

impl Selector {
    pub(super) fn new(root: &Path, filter: Filter) -> Selector {
        let global = if filter.ignore { Gitignore::global().0 } else { Gitignore::empty() };

        Selector { root: root.to_path_buf(), filter, global, folders: HashMap::new() }
    }

    pub(super) fn shows(&mut self, path: &Path, is_dir: bool) -> bool {
        let Some(name) = path.file_name() else {
            return false;
        };

        if !self.within(path.components().count()) {
            return false;
        }

        if self.filter.exclude.iter().any(|excluded| name == excluded.as_str()) {
            return false;
        }

        if self.filter.skip_hidden && name.as_encoded_bytes().starts_with(b".") {
            return false;
        }

        let full = self.root.join(path);

        !(self.filter.ignore && self.ignored(&full, is_dir))
    }

    pub(super) fn shows_with_folders(&mut self, path: &Path, is_dir: bool) -> bool {
        let mut folders: Vec<&Path> = path.ancestors().skip(1).filter(|folder| folder.file_name().is_some()).collect();

        folders.reverse();

        for folder in folders {
            if !self.shows(folder, true) {
                return false;
            }
        }

        self.shows(path, is_dir)
    }

    pub(super) fn goes_into(&self, folder: &Path) -> bool {
        self.within(folder.components().count() + 1)
    }

    pub(super) fn heard(&mut self, path: &Path) {
        let ignore_file = path.file_name().is_some_and(|name| name == ".ignore" || name == ".gitignore");

        if let Some(folder) = path.parent()
            && ignore_file
        {
            self.folders.retain(|cached, _| !cached.starts_with(folder));
        }
    }

    fn within(&self, depth: usize) -> bool {
        self.filter.depth.is_none_or(|most| depth <= most)
    }

    // ripgrep's precedence (https://github.com/BurntSushi/ripgrep/blob/master/GUIDE.md#automatic-filtering)
    // over git's (https://git-scm.com/docs/gitignore): every `.ignore` from the nearest folder up,
    // then every `.gitignore` up to the repository's root, then the repository's exclude, then
    // git's global file. The first that matches decides. The slow part of a walk: each path is
    // matched against the files of every folder above it, up to `/`.
    fn ignored(&mut self, path: &Path, is_dir: bool) -> bool {
        let Some(parent) = path.parent() else {
            return false;
        };
        let nearest = self.folder(parent);

        for folder in up(&nearest) {
            if let Some(ignored) = decided(folder.ignore.matched(path, is_dir)) {
                return ignored;
            }
        }

        let Some(repository) = up(&nearest).find(|folder| folder.repository_exclude.is_some()) else {
            return false;
        };

        for folder in up(&nearest) {
            if let Some(ignored) = decided(folder.gitignore.matched(path, is_dir)) {
                return ignored;
            }

            if folder.repository_exclude.is_some() {
                break;
            }
        }

        if let Some(exclude) = &repository.repository_exclude
            && let Some(ignored) = decided(exclude.matched(path, is_dir))
        {
            return ignored;
        }

        decided(self.global.matched(path, is_dir)).unwrap_or(false)
    }

    fn folder(&mut self, path: &Path) -> Arc<Folder> {
        if let Some(found) = self.folders.get(path) {
            return found.clone();
        }

        let above = path.parent().map(|parent| self.folder(parent));
        let folder = Arc::new(read(path, above));

        self.folders.insert(path.to_path_buf(), folder.clone());

        folder
    }
}

fn up(nearest: &Folder) -> impl Iterator<Item = &Folder> {
    successors(Some(nearest), |folder| folder.above.as_deref())
}

fn decided<T>(found: Match<T>) -> Option<bool> {
    match found {
        Match::None => None,
        Match::Ignore(_) => Some(true),
        Match::Whitelist(_) => Some(false),
    }
}

fn read(folder: &Path, above: Option<Arc<Folder>>) -> Folder {
    let repository = folder.join(".git").exists() || folder.join(".jj").exists();
    let repository_exclude = repository.then(|| matcher(folder, &common_dir(folder).join("info/exclude")));

    Folder {
        ignore: matcher(folder, &folder.join(".ignore")),
        gitignore: matcher(folder, &folder.join(".gitignore")),
        repository_exclude,
        above,
    }
}

fn matcher(folder: &Path, file: &Path) -> Gitignore {
    let mut builder = GitignoreBuilder::new(folder);

    builder.add(file);

    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

// The folder that holds a repository's `info`: `.git`, or for a worktree the repository's own
// (https://git-scm.com/docs/gitrepository-layout).
fn common_dir(folder: &Path) -> PathBuf {
    let git = folder.join(".git");
    let Ok(text) = fs::read_to_string(&git) else {
        return git;
    };
    let Some(named) = text.trim_end().strip_prefix("gitdir: ") else {
        return git;
    };
    let dir = folder.join(named);

    match fs::read_to_string(dir.join("commondir")) {
        Ok(common) => dir.join(common.trim_end()),
        Err(_) => dir,
    }
}
