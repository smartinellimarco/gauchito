use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use tokio::sync::futures::Notified;
use tokio::sync::{Notify, mpsc};

use gauchito_core::disk;

#[derive(Default)]
pub(crate) struct Files {
    writing: Cell<usize>,
    works_in: RefCell<Vec<PathBuf>>,
    changes: Notify,
    watcher: RefCell<Option<disk::Watcher>>,
}

impl Files {
    pub(crate) fn begin_write(&self) {
        self.writing.set(self.writing.get() + 1);
    }

    pub(crate) fn end_write(&self) {
        self.writing.set(self.writing.get() - 1);
    }

    pub(crate) fn writing(&self) -> bool {
        self.writing.get() > 0
    }

    pub(crate) fn enter(&self, folders: &[PathBuf]) {
        self.works_in.borrow_mut().extend_from_slice(folders);
    }

    pub(crate) fn leave(&self, folders: &[PathBuf]) {
        let mut works_in = self.works_in.borrow_mut();

        for folder in folders {
            if let Some(at) = works_in.iter().position(|held| held == folder) {
                works_in.swap_remove(at);
            }
        }
    }

    pub(crate) fn works_in(&self, folder: &Path) -> bool {
        self.works_in.borrow().iter().any(|held| held == folder)
    }

    pub(crate) fn recheck(&self) {
        self.changes.notify_waiters();
    }

    pub(crate) fn changed(&self) -> Notified<'_> {
        self.changes.notified()
    }

    pub(crate) fn watch(self: &Rc<Self>, folder: &Path) -> anyhow::Result<Watching> {
        let mut watcher = self.watcher.borrow_mut();

        if watcher.is_none() {
            *watcher = Some(self.start_watcher()?);
        }

        if let Some(watcher) = watcher.as_mut() {
            watcher.watch(folder)?;
        }

        Ok(Watching { files: self.clone(), folder: folder.to_path_buf() })
    }

    #[cfg(test)]
    pub(crate) fn watching(&self) -> usize {
        self.watcher.borrow().as_ref().map_or(0, |watcher| watcher.watching())
    }

    fn start_watcher(self: &Rc<Self>) -> anyhow::Result<disk::Watcher> {
        let (changes, mut heard) = mpsc::unbounded_channel();
        let watcher = disk::Watcher::new(move || {
            let _ = changes.send(());
        })?;
        let files = self.clone();

        tokio::task::spawn_local(async move {
            while heard.recv().await.is_some() {
                files.recheck();
            }
        });

        Ok(watcher)
    }
}

pub(crate) struct Watching {
    files: Rc<Files>,
    folder: PathBuf,
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(watcher) = self.files.watcher.borrow_mut().as_mut() {
            watcher.unwatch(&self.folder);
        }
    }
}
