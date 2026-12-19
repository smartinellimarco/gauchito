use std::cell::Cell;

use super::Mailbox;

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

#[test]
fn values_wait_for_readers_and_readers_for_values_in_order() {
    let mailbox = Mailbox::default();

    mailbox.send(1);
    mailbox.send(2);
    assert_eq!(mailbox.recv(any).try_recv(), Ok(1));
    assert_eq!(mailbox.recv(any).try_recv(), Ok(2));

    let mut first = mailbox.recv(any);
    let mut second = mailbox.recv(any);

    mailbox.send(3);
    mailbox.send(4);
    assert_eq!((first.try_recv(), second.try_recv()), (Ok(3), Ok(4)));
}

#[test]
fn a_reader_takes_the_first_value_it_accepts_and_leaves_the_rest() {
    let mailbox = Mailbox::default();
    let mut even = mailbox.recv(|n: &u32| *n == 2);

    mailbox.send(1);
    mailbox.send(2);
    assert_eq!(even.try_recv(), Ok(2));
    assert_eq!(mailbox.recv(any).try_recv(), Ok(1));
}

#[test]
fn a_reader_that_is_gone_gives_its_place() {
    let mailbox = Mailbox::default();
    let gone = mailbox.recv(any);
    let mut next = mailbox.recv(any);

    drop(gone);
    mailbox.send(1);
    assert_eq!(next.try_recv(), Ok(1));
    assert!(!mailbox.has_reader());
}

#[test]
fn a_closed_mailbox_gives_what_it_holds_and_then_ends() {
    let mailbox = Mailbox::default();

    mailbox.send(1);
    mailbox.close();
    assert!(!mailbox.send(2));
    assert_eq!(mailbox.recv(any).try_recv(), Ok(1));
    assert!(mailbox.recv(any).blocking_recv().is_err());

    let mailbox = Mailbox::default();
    let waiting = mailbox.recv(any);

    mailbox.close();
    assert!(waiting.blocking_recv().is_err());
}
