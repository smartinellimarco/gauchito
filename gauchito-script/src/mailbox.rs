use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use tokio::sync::oneshot;

struct Reader<T> {
    accepts: Box<dyn Fn(&T) -> bool>,
    give: oneshot::Sender<Given<T>>,
    #[cfg(test)]
    _counted: tests::Counted,
}

// A mailbox with selective receive, as Erlang's: values in the order they came, and readers in the
// order they asked, each waiting for a value it accepts
// (https://www.erlang.org/doc/system/ref_man_processes.html#receiving-signals). A reader is gone once
// what `recv` gave it is dropped, and a value it was given and never opened goes back to its place.
pub(crate) struct Mailbox<T> {
    values: RefCell<VecDeque<(u64, T)>>,
    sent: Cell<u64>,
    readers: RefCell<VecDeque<Reader<T>>>,
    closed: Cell<bool>,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Mailbox<T> {
        Mailbox {
            values: RefCell::default(),
            sent: Cell::new(0),
            readers: RefCell::default(),
            closed: Cell::new(false),
        }
    }
}

pub(crate) struct Given<T> {
    value: Option<(u64, T)>,
    mailbox: Rc<Mailbox<T>>,
}

impl<T> Given<T> {
    pub(crate) fn open(mut self) -> T {
        let (_, value) = self.value.take().expect("opened once");

        value
    }
}

impl<T> Drop for Given<T> {
    fn drop(&mut self) {
        if let Some((at, value)) = self.value.take() {
            self.mailbox.put(at, value);
        }
    }
}

impl<T> Mailbox<T> {
    pub(crate) fn send(self: &Rc<Self>, value: T) -> bool {
        if self.closed.get() {
            return false;
        }

        let at = self.sent.get();

        self.sent.set(at + 1);
        self.put(at, value);

        true
    }

    fn put(self: &Rc<Self>, at: u64, value: T) {
        match self.reader_of(&value) {
            Some(reader) => {
                let _ = reader.give.send(self.given(at, value));
            }
            None => {
                let mut values = self.values.borrow_mut();
                let place = values.partition_point(|(other, _)| *other < at);

                values.insert(place, (at, value));
            }
        }
    }

    fn given(self: &Rc<Self>, at: u64, value: T) -> Given<T> {
        Given { value: Some((at, value)), mailbox: self.clone() }
    }

    fn reader_of(&self, value: &T) -> Option<Reader<T>> {
        self.forget_the_gone();

        let mut readers = self.readers.borrow_mut();
        let at = readers.iter().position(|reader| (reader.accepts)(value))?;

        readers.remove(at)
    }

    // Answers an error once the mailbox is closed and holds nothing the reader accepts.
    pub(crate) fn recv(self: &Rc<Self>, accepts: impl Fn(&T) -> bool + 'static) -> oneshot::Receiver<Given<T>> {
        let (give, got) = oneshot::channel();

        if let Some((at, value)) = self.find(&accepts) {
            let _ = give.send(self.given(at, value));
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

    pub(crate) fn take(&self) -> Option<T> {
        let (_, value) = self.values.borrow_mut().pop_front()?;

        Some(value)
    }

    fn find(&self, accepts: impl Fn(&T) -> bool) -> Option<(u64, T)> {
        let mut values = self.values.borrow_mut();
        let at = values.iter().position(|(_, value)| accepts(value))?;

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
