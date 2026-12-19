use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use tokio::sync::Notify;

use gauchito_core::disk;

#[derive(Default)]
pub(crate) struct Files {
    writing: Cell<usize>,
    works_in: RefCell<Vec<PathBuf>>,
    pub(crate) changes: Notify,
    pub(crate) watcher: RefCell<Option<disk::Watcher>>,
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
}
