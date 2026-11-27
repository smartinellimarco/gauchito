use std::collections::HashMap;
use std::path::{Path, PathBuf};

use notify::Watcher as _;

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
