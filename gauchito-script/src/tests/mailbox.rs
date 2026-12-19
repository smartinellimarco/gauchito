use std::cell::Cell;

use super::*;

thread_local!(static WAITING: Cell<usize> = const { Cell::new(0) });

// The readers that wait on this thread, in any mailbox: they wait on the world, so a host with
// nothing else in flight has settled.
pub(crate) struct Counted;

impl Counted {
    pub(crate) fn new() -> Counted {
        WAITING.set(WAITING.get() + 1);

        Counted
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        WAITING.set(WAITING.get() - 1);
    }
}

pub(crate) fn waiting() -> usize {
    WAITING.get()
}

fn any(_: &u32) -> bool {
    true
}

fn got(reader: &mut oneshot::Receiver<Given<u32>>) -> Option<u32> {
    let given = reader.try_recv().ok()?;

    Some(given.open())
}

#[test]
fn values_wait_for_readers_and_readers_for_values_in_order() {
    let mailbox = Rc::new(Mailbox::default());

    mailbox.send(1);
    mailbox.send(2);
    assert_eq!(got(&mut mailbox.recv(any)), Some(1));
    assert_eq!(got(&mut mailbox.recv(any)), Some(2));

    let mut first = mailbox.recv(any);
    let mut second = mailbox.recv(any);

    mailbox.send(3);
    mailbox.send(4);
    assert_eq!((got(&mut first), got(&mut second)), (Some(3), Some(4)));
}

#[test]
fn a_reader_takes_the_first_value_it_accepts_and_leaves_the_rest() {
    let mailbox = Rc::new(Mailbox::default());
    let mut even = mailbox.recv(|n: &u32| *n == 2);

    mailbox.send(1);
    mailbox.send(2);
    assert_eq!(got(&mut even), Some(2));
    assert_eq!(got(&mut mailbox.recv(any)), Some(1));
}

#[test]
fn a_reader_that_is_gone_gives_its_place() {
    let mailbox = Rc::new(Mailbox::default());
    let gone = mailbox.recv(any);
    let mut next = mailbox.recv(any);

    drop(gone);
    mailbox.send(1);
    assert_eq!(got(&mut next), Some(1));
    assert!(!mailbox.has_reader());
}

#[test]
fn a_closed_mailbox_gives_what_it_holds_and_then_ends() {
    let mailbox = Rc::new(Mailbox::default());

    mailbox.send(1);
    mailbox.close();
    assert!(!mailbox.send(2));
    assert_eq!(got(&mut mailbox.recv(any)), Some(1));
    assert!(mailbox.recv(any).blocking_recv().is_err());

    let mailbox = Rc::new(Mailbox::default());
    let waiting = mailbox.recv(any);

    mailbox.close();
    assert!(waiting.blocking_recv().is_err());
}

#[test]
fn what_a_reader_was_given_and_never_opened_goes_back_to_its_place() {
    let mailbox = Rc::new(Mailbox::default());
    let first = mailbox.recv(any);
    let second = mailbox.recv(any);

    mailbox.send(1);
    mailbox.send(2);
    mailbox.send(3);
    drop(first);
    drop(second);

    for value in 1..4 {
        assert_eq!(got(&mut mailbox.recv(any)), Some(value));
    }

    let gone = mailbox.recv(any);
    let mut next = mailbox.recv(any);

    mailbox.send(4);
    drop(gone);
    assert_eq!(got(&mut next), Some(4));
}
