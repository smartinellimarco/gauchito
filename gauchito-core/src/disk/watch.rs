use std::collections::HashMap;
use std::path::{Path, PathBuf};

use notify::Watcher as _;

use super::folder;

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
        exclude: Vec<String>,
        on_change: impl Fn(PathBuf, Change) + Send + 'static,
    ) -> anyhow::Result<TreeWatcher> {
        folder(dir)?;

        let mut inner = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else {
                return;
            };

            for path in event.paths {
                let excluded =
                    path.components().any(|part| exclude.iter().any(|name| part.as_os_str() == name.as_str()));

                if excluded {
                    continue;
                }

                if let Some(change) = change_of(&event.kind, &path) {
                    on_change(path, change);
                }
            }
        })?;

        inner.watch(dir, notify::RecursiveMode::Recursive)?;

        Ok(TreeWatcher { _inner: inner })
    }
}

fn change_of(kind: &notify::EventKind, path: &Path) -> Option<Change> {
    use notify::EventKind;
    use notify::event::ModifyKind;

    match kind {
        EventKind::Create(_) => Some(Change::Created),
        EventKind::Remove(_) => Some(Change::Removed),
        EventKind::Modify(ModifyKind::Name(_)) => {
            if path.exists() {
                return Some(Change::Created);
            }

            Some(Change::Removed)
        }
        EventKind::Modify(_) | EventKind::Any | EventKind::Other => Some(Change::Changed),
        EventKind::Access(_) => None,
    }
}
