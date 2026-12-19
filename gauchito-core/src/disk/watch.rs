use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use notify::Watcher as _;
use notify::event::{EventKind, ModifyKind, RemoveKind};

use super::filter::{Filter, Selector};
use super::{folder, look};

// Folders watched for as long as anyone asks for them: the first ask starts watching, the last
// letting go ends it. `on_change` runs on notify's own thread and says nothing of what changed:
// whoever listens looks again.
pub struct Watcher {
    inner: notify::RecommendedWatcher,
    counts: HashMap<PathBuf, usize>,
}

impl Watcher {
    pub fn new(on_change: impl Fn() + Send + 'static) -> anyhow::Result<Watcher> {
        let inner = notify::recommended_watcher(move |_| on_change())?;

        Ok(Watcher { inner, counts: HashMap::new() })
    }

    pub fn watch(&mut self, dir: &Path) -> anyhow::Result<()> {
        let count = self.counts.get(dir).copied().unwrap_or(0);

        if count == 0 {
            self.inner.watch(dir, notify::RecursiveMode::NonRecursive)?;
        }

        self.counts.insert(dir.to_path_buf(), count + 1);

        Ok(())
    }

    pub fn unwatch(&mut self, dir: &Path) {
        let Some(count) = self.counts.get_mut(dir) else {
            return;
        };

        *count -= 1;

        if *count == 0 {
            self.counts.remove(dir);
            // A folder that is gone was let go of already.
            let _ = self.inner.unwatch(dir);
        }
    }

    pub fn watching(&self) -> usize {
        self.counts.values().sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Created,
    Changed,
    Removed,
}

pub struct TreeWatcher {
    _inner: notify::RecommendedWatcher,
}

impl TreeWatcher {
    pub fn new(
        dir: &Path,
        filter: Filter,
        on_change: impl Fn(String, Change) + Send + 'static,
    ) -> anyhow::Result<TreeWatcher> {
        folder(dir)?;

        let root = fs::canonicalize(dir)?;
        let watched = root.clone();
        let mut selector = Selector::new(&root, filter);
        let mut inner = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else {
                return;
            };

            for path in &event.paths {
                if let Some((named, change)) = told(&mut selector, &root, &event.kind, path) {
                    on_change(named, change);
                }
            }
        })?;

        inner.watch(&watched, notify::RecursiveMode::Recursive)?;

        Ok(TreeWatcher { _inner: inner })
    }
}

fn told(selector: &mut Selector, root: &Path, kind: &EventKind, path: &Path) -> Option<(String, Change)> {
    let relative = path.strip_prefix(root).ok()?;

    if relative.as_os_str().is_empty() {
        return None;
    }

    selector.heard(path);

    let found = look(path, false);
    let change = change_of(kind, &found)?;
    let looked_dir = matches!(&found, Ok(Some(meta)) if meta.is_dir());
    let removed_dir = matches!(kind, EventKind::Remove(RemoveKind::Folder));

    if !selector.shows_with_folders(relative, looked_dir || removed_dir) {
        return None;
    }

    let mut named = relative.to_string_lossy().into_owned();

    if looked_dir && change != Change::Removed {
        named.push('/');
    }

    Some((named, change))
}

fn change_of(kind: &EventKind, found: &io::Result<Option<fs::Metadata>>) -> Option<Change> {
    match kind {
        EventKind::Create(_) => Some(Change::Created),
        EventKind::Remove(_) => Some(Change::Removed),
        EventKind::Modify(ModifyKind::Name(_)) => match found {
            Ok(Some(_)) => Some(Change::Created),
            Ok(None) => Some(Change::Removed),
            Err(_) => Some(Change::Changed),
        },
        EventKind::Modify(_) | EventKind::Any | EventKind::Other => Some(Change::Changed),
        EventKind::Access(_) => None,
    }
}
