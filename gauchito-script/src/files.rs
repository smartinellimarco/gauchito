use std::cell::{Cell, RefCell};

use tokio::sync::Notify;

use gauchito_core::disk;

#[derive(Default)]
pub(crate) struct Files {
    writing: Cell<usize>,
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

    pub(crate) fn recheck(&self) {
        self.changes.notify_waiters();
    }
}
