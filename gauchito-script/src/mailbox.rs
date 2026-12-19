use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use tokio::sync::oneshot;

struct Reader<T> {
    accepts: Box<dyn Fn(&T) -> bool>,
    give: oneshot::Sender<T>,
    #[cfg(test)]
    _counted: tests::Counted,
}

// A mailbox with selective receive, as Erlang's: values in the order they came, and readers in the
// order they asked, each waiting for a value it accepts
// (https://www.erlang.org/doc/system/ref_man_processes.html#receiving-signals). A reader is gone once
// what `recv` gave it is dropped.
pub(crate) struct Mailbox<T> {
    values: RefCell<VecDeque<T>>,
    readers: RefCell<VecDeque<Reader<T>>>,
    closed: Cell<bool>,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Mailbox<T> {
        Mailbox { values: RefCell::default(), readers: RefCell::default(), closed: Cell::new(false) }
    }
}

impl<T> Mailbox<T> {
    pub(crate) fn send(&self, value: T) -> bool {
        if self.closed.get() {
            return false;
        }

        self.forget_the_gone();

        let mut readers = self.readers.borrow_mut();
        let reader = readers.iter().position(|reader| (reader.accepts)(&value));

        match reader.and_then(|at| readers.remove(at)) {
            Some(reader) => {
                let _ = reader.give.send(value);
            }
            None => self.values.borrow_mut().push_back(value),
        }

        true
    }

    // Answers an error once the mailbox is closed and holds nothing the reader accepts.
    pub(crate) fn recv(&self, accepts: impl Fn(&T) -> bool + 'static) -> oneshot::Receiver<T> {
        let (give, got) = oneshot::channel();

        if let Some(value) = self.take(&accepts) {
            let _ = give.send(value);
        } else if !self.closed.get() {
            self.forget_the_gone();
            self.readers.borrow_mut().push_back(Reader {
                accepts: Box::new(accepts),
                give,
                #[cfg(test)]
                _counted: tests::Counted::new(),
            });
        }

        got
    }

    pub(crate) fn take(&self, accepts: impl Fn(&T) -> bool) -> Option<T> {
        let mut values = self.values.borrow_mut();
        let at = values.iter().position(accepts)?;

        values.remove(at)
    }

    pub(crate) fn close(&self) {
        self.closed.set(true);
        self.readers.borrow_mut().clear();
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed.get()
    }

    pub(crate) fn has_reader(&self) -> bool {
        self.forget_the_gone();

        !self.readers.borrow().is_empty()
    }

    fn forget_the_gone(&self) {
        self.readers.borrow_mut().retain(|reader| !reader.give.is_closed());
    }
}

#[cfg(test)]
#[path = "tests/mailbox.rs"]
pub(crate) mod tests;
